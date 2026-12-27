//! Por onde se começa um tipo novo: um dos que o produto embarca, ou uma folha em
//! branco. Nada nasce aqui, o modelo só preenche o formulário.
use super::{SHEET, intro};
use crate::assets::icon;
use crate::client::Client;
use crate::copy::settings::media_types as copy;
use crate::theme::ActivePalette as _;
use crate::widgets::{fine_print, pressable};
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::Template;

/// `None` é do zero.
pub struct Picked(pub Option<Box<Template>>);

pub struct Templates {
    templates: Vec<Template>,
}

impl EventEmitter<Picked> for Templates {}

pub fn open(client: Client, window: &mut Window, cx: &mut App) -> Entity<Templates> {
    let picker = cx.new(|cx: &mut Context<Templates>| {
        let asking = cx.background_spawn(async move { client.templates() });
        cx.spawn(async move |this, cx| {
            // Sem resposta, começar do zero continua valendo.
            if let Ok(templates) = asking.await {
                this.update(cx, |this: &mut Templates, cx| {
                    this.templates = templates;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        Templates {
            templates: Vec::new(),
        }
    });
    let sheet = picker.clone();
    window.open_sheet(cx, move |panel, _, cx| {
        panel
            .size(SHEET)
            .resizable(false)
            .bg(cx.palette().card)
            .title(copy::TEMPLATES)
            .child(sheet.clone())
    });
    picker
}

/// O nome em inglês diz qual modelo é. As outras línguas vão junto para a folha.
fn name(template: &Template) -> String {
    let named = template.names.get("en");
    named.map_or(&template.slug, |text| &text.name).clone()
}

impl Render for Templates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let rows: Vec<_> = self
            .templates
            .iter()
            .enumerate()
            .map(|(index, template)| {
                let (name, free) = (name(template), !template.installed);
                let picked = template.clone();
                pressable(("template", index), name.clone(), free, cx)
                    .w_full()
                    .h(px(56.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_size(px(14.))
                    .child(icon(
                        format!("icons/{}.svg", template.icon),
                        18.,
                        palette.muted,
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .when(!free, |this| {
                        this.child(fine_print(copy::INSTALLED, cx).flex_none())
                    })
                    .when(free, |this| {
                        this.hover(|style| style.bg(palette.raised))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(Picked(Some(Box::new(picked.clone()))));
                            }))
                    })
            })
            .collect();
        div()
            .pb_4()
            .child(intro(copy::TEMPLATES_BODY, cx))
            .child(div().mt_4().mx(px(-12.)).children(rows))
            .child(
                div()
                    .mt_4()
                    .pt_4()
                    .border_t_1()
                    .border_color(palette.line)
                    .child(
                        pressable("from-scratch", copy::SCRATCH, true, cx)
                            .mx(px(-12.))
                            .p_3()
                            .flex()
                            .items_center()
                            .gap_3()
                            .hover(|style| style.bg(palette.raised))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(px(14.)).child(copy::SCRATCH))
                                    .child(fine_print(copy::SCRATCH_BODY, cx)),
                            )
                            .child(icon("icons/arrow-right.svg", 16., palette.faint))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Picked(None)))),
                    ),
            )
    }
}
