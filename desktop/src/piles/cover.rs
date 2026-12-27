//! A capa que a pessoa escolhe: ler o arquivo, enquadrar, e cortar.
use anyhow::{Result, ensure};
use gpui_kit::*;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, Frame, ImageDecoder as _, ImageFormat, ImageReader};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

/// O teto do servidor.
const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// O lado do que se grava: a capa aparece com 200px, e numa tela 2× são estes.
const SIDE: u32 = 400;

/// O lado da prévia, com a imagem inteira dentro.
pub const PREVIEW: f32 = 224.;

#[derive(Debug, PartialEq)]
pub enum Unusable {
    TooLarge,
    Unreadable,
}

/// O quadrado que se escolhe. Ele é o maior que cabe, então só anda no lado comprido
/// da imagem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    width: u32,
    height: u32,
    /// Em pixels da imagem, a partir do começo do lado comprido.
    at: f32,
}

impl Framing {
    fn centered(width: u32, height: u32) -> Self {
        let mut this = Self {
            width,
            height,
            at: 0.,
        };
        this.at = this.slack() / 2.;
        this
    }

    fn slack(&self) -> f32 {
        self.width.abs_diff(self.height) as f32
    }

    fn is_wide(&self) -> bool {
        self.width > self.height
    }

    /// Quantos pixels da prévia valem um da imagem.
    fn scale(&self) -> f32 {
        PREVIEW / self.width.max(self.height) as f32
    }

    /// Onde ele fica depois de o ponteiro andar isto na prévia.
    pub fn moved(self, by: Point<Pixels>) -> Self {
        let along = if self.is_wide() { by.x } else { by.y };
        let at = self.at + f32::from(along) / self.scale();
        Self {
            at: at.clamp(0., self.slack()),
            ..self
        }
    }

    /// Onde a imagem inteira fica na prévia.
    pub fn image(&self) -> Bounds<Pixels> {
        let scaled = |length: u32| length as f32 * self.scale();
        let (width, height) = (scaled(self.width), scaled(self.height));
        bounds(
            point(px((PREVIEW - width) / 2.), px((PREVIEW - height) / 2.)),
            size(px(width), px(height)),
        )
    }

    /// Onde o quadrado fica na prévia.
    pub fn square(&self) -> Bounds<Pixels> {
        let image = self.image();
        let side = image.size.width.min(image.size.height);
        let along = px(self.at * self.scale());
        let offset = if self.is_wide() {
            point(along, px(0.))
        } else {
            point(px(0.), along)
        };
        bounds(image.origin + offset, size(side, side))
    }

    /// O que sobra da imagem dos dois lados do quadrado.
    pub fn outside(&self) -> [Bounds<Pixels>; 2] {
        let (image, square) = (self.image(), self.square());
        let end = image.bottom_right();
        if self.is_wide() {
            [
                Bounds::from_corners(image.origin, square.bottom_left()),
                Bounds::from_corners(square.top_right(), end),
            ]
        } else {
            [
                Bounds::from_corners(image.origin, square.top_right()),
                Bounds::from_corners(square.bottom_left(), end),
            ]
        }
    }
}

pub struct Picture {
    pub pixels: Arc<DynamicImage>,
    pub preview: Arc<RenderImage>,
    pub frame: Framing,
}

impl Picture {
    /// `scale` é quantos pixels a tela tem por ponto.
    pub fn open(path: &Path, scale: f32) -> Result<Self, Unusable> {
        let length = std::fs::metadata(path).map_or(0, |file| file.len());
        if length > MAX_BYTES {
            return Err(Unusable::TooLarge);
        }
        let pixels = std::fs::read(path)
            .map_err(Into::into)
            .and_then(|bytes| decode(&bytes))
            .map_err(|_| Unusable::Unreadable)?;
        let side = (PREVIEW * scale).ceil() as u32;
        let preview = if pixels.width().max(pixels.height()) > side {
            pixels.resize(side, side, FilterType::CatmullRom)
        } else {
            pixels.clone()
        };
        let mut preview = preview.into_rgba8();
        // O GPUI espera BGRA.
        for pixel in preview.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Ok(Self {
            frame: Framing::centered(pixels.width(), pixels.height()),
            pixels: Arc::new(pixels),
            preview: Arc::new(RenderImage::new(vec![Frame::new(preview)])),
        })
    }
}

fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(
        matches!(
            reader.format(),
            Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
        ),
        "not a cover"
    );
    let mut decoder = reader.into_decoder()?;
    // A foto de celular vem deitada, com o lado de cima anotado ao lado.
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Corta o quadrado e o reduz, sem nunca ampliar. Volta com o tipo do arquivo.
pub fn crop(image: &DynamicImage, frame: Framing) -> Result<(Vec<u8>, &'static str)> {
    let side = frame.width.min(frame.height);
    let at = frame.at.round() as u32;
    let (x, y) = if frame.is_wide() { (at, 0) } else { (0, at) };
    let mut square = image.crop_imm(x, y, side, side);
    if side > SIDE {
        square = square.resize_exact(SIDE, SIDE, FilterType::CatmullRom);
    }
    let square = square.into_rgba8();
    let clear = square.pixels().any(|pixel| pixel.0[3] < u8::MAX);
    let square = DynamicImage::from(square);
    let mut bytes = Vec::new();
    if clear {
        square.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
        return Ok((bytes, "image/png"));
    }
    square
        .into_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 85))?;
    Ok((bytes, "image/jpeg"))
}

#[cfg(test)]
mod tests {
    use super::{Framing, crop, decode};
    use core::prelude::v1::test;
    use gpui_kit::{Bounds, point, px, size};
    use image::{DynamicImage, Rgba, RgbaImage};

    #[test]
    fn the_square_follows_the_pointer_and_stays_inside() {
        let frame = Framing::centered(448, 224);
        let square = |frame: Framing| {
            let square = frame.square();
            assert_eq!(square.size, size(px(112.), px(112.)));
            (f32::from(square.left()), f32::from(square.top()))
        };
        assert_eq!(square(frame), (56., 56.));
        assert_eq!(square(frame.moved(point(px(20.), px(30.)))), (76., 56.));
        assert_eq!(square(frame.moved(point(px(-500.), px(0.)))), (0., 56.));
        assert_eq!(square(frame.moved(point(px(500.), px(0.)))), (112., 56.));

        let tall = Framing::centered(100, 200);
        assert_eq!(square(tall.moved(point(px(9.), px(-6.)))), (56., 50.));
        let [above, below] = tall.outside();
        assert_eq!(
            above,
            Bounds::from_corners(tall.image().origin, tall.square().top_right())
        );
        assert_eq!(below.bottom(), px(224.));
        let even = Framing::centered(90, 90);
        assert_eq!(even.moved(point(px(40.), px(40.))), even);
    }

    #[test]
    fn cuts_what_was_framed_and_never_enlarges() {
        // Vermelho à esquerda, azul à direita.
        let picture = |width, height| {
            DynamicImage::from(RgbaImage::from_fn(width, height, |x, _| {
                let (red, blue) = if x < width / 2 { (255, 0) } else { (0, 255) };
                Rgba([red, 0, blue, 255])
            }))
        };
        for (width, height, side) in [(1600, 800, 400), (200, 100, 100)] {
            let image = picture(width, height);
            let right = Framing::centered(width, height).moved(point(px(500.), px(0.)));
            let (bytes, kind) = crop(&image, right).unwrap();
            assert_eq!(kind, "image/jpeg");
            let cover = decode(&bytes).unwrap().into_rgb8();
            assert_eq!(cover.dimensions(), (side, side));
            let [red, _, blue] = cover.get_pixel(2, 2).0;
            assert!(red < 40 && blue > 200, "{red} {blue}");
        }
    }

    #[test]
    fn keeps_what_is_transparent() {
        let clear = DynamicImage::from(RgbaImage::new(10, 10));
        let (bytes, kind) = crop(&clear, Framing::centered(10, 10)).unwrap();
        assert_eq!(kind, "image/png");
        assert_eq!(decode(&bytes).unwrap().into_rgba8().get_pixel(5, 5).0[3], 0);
        assert!(decode(b"GIF89a").is_err());
    }
}
