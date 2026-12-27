//! As capas que estão na tela. Quem sai dela solta a imagem na hora, e a imagem é
//! reduzida ao tamanho em que aparece ANTES de ir para a placa de vídeo.
use crate::client::Client;
use anyhow::{Result, anyhow};
use gpui_kit::*;
use image::{DynamicImage, Frame, imageops::FilterType};
use std::collections::{HashMap, VecDeque, hash_map::Entry};
use std::sync::Arc;

/// A mesma fila de quatro do client web: capa que o servidor ainda não tem espera
/// o provedor, e uma tela cheia delas não pode ocupar tudo.
const LANES: usize = 4;

enum Cover {
    Waiting,
    Ready(Arc<RenderImage>),
    Missing,
}

pub struct Covers {
    client: Client,
    /// Cada imagem com o endereço de onde ela veio.
    covers: HashMap<i64, (String, Cover)>,
    queue: VecDeque<(i64, String)>,
    active: usize,
    /// Em pixels de tela.
    size: (u32, u32),
}

impl Covers {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            covers: HashMap::new(),
            queue: VecDeque::new(),
            active: 0,
            size: (0, 0),
        }
    }

    pub fn image(&self, id: i64) -> Option<Arc<RenderImage>> {
        match &self.covers.get(&id)?.1 {
            Cover::Ready(image) => Some(image.clone()),
            Cover::Waiting | Cover::Missing => None,
        }
    }

    /// A capa mudou no servidor: a próxima pintura pede de novo.
    pub fn forget(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some((_, Cover::Ready(image))) = self.covers.remove(&id) {
            cx.drop_image(image, None);
        }
        cx.notify();
    }

    /// Solta tudo. A tela saiu da frente, ou acabou.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        self.queue.clear();
        for (_, cover) in std::mem::take(&mut self.covers).into_values() {
            if let Cover::Ready(image) = cover {
                cx.drop_image(image, None);
            }
        }
    }

    /// Passa a segurar exatamente estas capas, neste tamanho.
    pub fn hold<'a>(
        &mut self,
        wanted: impl IntoIterator<Item = (i64, &'a str)>,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scale = window.scale_factor();
        let pixels = |length: Pixels| (f32::from(length) * scale).ceil() as u32;
        let size = (pixels(size.width), pixels(size.height));
        let wanted: Vec<(i64, &str)> = wanted.into_iter().collect();
        let paths: HashMap<i64, &str> = wanted.iter().copied().collect();
        let resized = self.size != size;
        self.size = size;

        let gone: Vec<i64> = self
            .covers
            .iter()
            .filter(|(id, (path, _))| resized || paths.get(id) != Some(&path.as_str()))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some((_, Cover::Ready(image))) = self.covers.remove(&id) {
                cx.drop_image(image, Some(window));
            }
        }
        self.queue.retain(|(id, _)| self.covers.contains_key(id));

        for (id, path) in wanted {
            if let Entry::Vacant(place) = self.covers.entry(id) {
                place.insert((path.to_owned(), Cover::Waiting));
                self.queue.push_back((id, path.to_owned()));
            }
        }
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.active < LANES {
            let Some((id, path)) = self.queue.pop_front() else {
                return;
            };
            self.active += 1;
            let (client, size) = (self.client.clone(), self.size);
            let asked = path.clone();
            let work = cx.background_spawn(async move { load(&client, &asked, size) });
            cx.spawn(async move |this, cx| {
                let image = work.await;
                this.update(cx, |this, cx| {
                    this.active -= 1;
                    // Saiu da tela, ou mudou de tamanho, enquanto baixava.
                    if this.size == size
                        && let Some((held, cover)) = this.covers.get_mut(&id)
                        && *held == path
                    {
                        *cover = image.map_or(Cover::Missing, Cover::Ready);
                        cx.notify();
                    }
                    this.pump(cx);
                })
                .ok();
            })
            .detach();
        }
    }
}

/// Corta a capa na proporção da caixa e a reduz se for maior. O GPUI não corta o que
/// passa da caixa, então a proporção errada vazaria por baixo da carta.
fn fit(image: DynamicImage, (width, height): (u32, u32)) -> DynamicImage {
    if image.width() > width && image.height() > height {
        return image.resize_to_fill(width, height, FilterType::CatmullRom);
    }
    let scale = f64::min(
        f64::from(image.width()) / f64::from(width),
        f64::from(image.height()) / f64::from(height),
    );
    let part = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
    let (width, height) = (part(width), part(height));
    let left = image.width().saturating_sub(width) / 2;
    let top = image.height().saturating_sub(height) / 2;
    image.crop_imm(left, top, width, height)
}

fn load(client: &Client, path: &str, size: (u32, u32)) -> Result<Arc<RenderImage>> {
    let bytes = client
        .art(path)
        .map_err(|failure| anyhow!("no cover: {failure:?}"))?;
    let image = image::load_from_memory(&bytes)?;
    let mut pixels = fit(image, size).into_rgba8();
    // O GPUI espera BGRA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::fit;
    use core::prelude::v1::test;
    use image::DynamicImage;

    #[test]
    fn a_cover_always_has_the_shape_of_its_box() {
        for (cover, expected) in [
            // Maior que a caixa: reduzida.
            ((1000, 1500), (300, 400)),
            // Menor: só cortada, sem inventar pixel.
            ((200, 300), (200, 267)),
            ((200, 200), (150, 200)),
            // Maior num lado só.
            ((1000, 200), (150, 200)),
        ] {
            let image = fit(DynamicImage::new_rgb8(cover.0, cover.1), (300, 400));
            assert_eq!((image.width(), image.height()), expected, "{cover:?}");
        }
    }
}
