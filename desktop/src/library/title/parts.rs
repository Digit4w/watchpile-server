//! As peças que as duas páginas de obra usam: a que está na biblioteca e a que ainda
//! é só do provedor.
use crate::assets::icon;
use crate::client::is_web;
use crate::copy::{ago, number, title as copy};
use crate::library::PADDING;
use crate::library::entry::type_icon;
use crate::shell::SIDEBAR;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Pressable, pressable};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Details, MediaType};

pub const COVER: Size<Pixels> = size(px(200.), px(300.));
/// O vão entre a coluna da capa e o resto.
const BESIDE: f32 = 32.;

/// A largura do que fica ao lado da capa.
pub fn body_width(window: &Window) -> Pixels {
    window.viewport_size().width - SIDEBAR - px(PADDING * 2. + BESIDE) - COVER.width
}

/// Não cabe o que se desenha na largura normal.
pub fn narrow(window: &Window) -> bool {
    body_width(window) < px(480.)
}

pub fn back(cx: &App) -> Pressable {
    let palette = cx.palette();
    pressable("back", copy::BACK, true, cx)
        .h_9()
        .ml(px(-8.))
        .pl_2()
        .pr_3()
        .flex()
        .items_center()
        .gap_1()
        .text_size(px(14.))
        .text_color(palette.muted)
        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
        .child(icon("icons/chevron-left.svg", 16., palette.muted))
        .child(copy::BACK)
}

/// A página, que rola inteira.
pub fn page(scroll: &ScrollHandle, back: Pressable, content: impl IntoElement) -> Div {
    div()
        .relative()
        .size_full()
        .child(
            div()
                .id("title")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .px(px(PADDING))
                .pt_4()
                .pb_8()
                .flex()
                .flex_col()
                .gap_4()
                .child(div().flex().flex_none().child(back))
                .child(content),
        )
        .vertical_scrollbar(scroll)
}

/// A coluna da capa, e ao lado o que a obra é.
pub fn columns(left: Div, right: Div) -> Div {
    div()
        .flex()
        .flex_none()
        .gap(px(BESIDE))
        .child(left.w(COVER.width).flex_none().flex().flex_col().gap_3())
        .child(right.flex_1().min_w_0().flex().flex_col().gap_8())
}

pub fn heading(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(11.))
        .text_color(cx.palette().faint)
        .child(label.into())
}

pub fn block(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(cx.palette().line)
}

/// Uma caixa da coluna. À direita do rótulo vai o estado dela, se houver.
pub fn rail(label: impl Into<SharedString>, extra: Option<AnyElement>, cx: &App) -> Div {
    block(cx).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .pt_2p5()
            .pb_1()
            .child(heading(label, cx))
            .children(extra),
    )
}

pub fn facts(label: &'static str, rows: Vec<(String, String)>, cx: &App) -> Option<Div> {
    let palette = cx.palette();
    (!rows.is_empty()).then(|| {
        rail(label, None, cx)
            .pb_2()
            .text_size(px(12.))
            .children(rows.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .child(div().flex_none().text_color(palette.faint).child(label))
                    .child(div().min_w_0().truncate().child(value))
            }))
    })
}

/// Uma parte da página, com o que resume ela à direita do nome.
pub fn section(title: impl Into<SharedString>, aside: Option<String>, cx: &App) -> Div {
    let title = title.into();
    div().flex().flex_col().gap_3().child(
        div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .children(aside.map(|aside| {
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(cx.palette().faint)
                    .child(aside)
            })),
    )
}

pub fn links(details: &Details, cx: &App) -> Option<Div> {
    let mut links = details
        .links
        .iter()
        // O endereço vem do provedor, e quem o abre é o sistema.
        .filter(|link| is_web(&link.url))
        .enumerate()
        .peekable();
    links.peek()?;
    Some(
        rail(copy::LINKS, None, cx)
            .pb_1p5()
            .children(links.map(|(index, link)| {
                let url = link.url.clone();
                pressable(("link", index), link.label.clone(), true, cx)
                    .role(Role::Link)
                    .mx_1p5()
                    .px_1p5()
                    .py_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_size(px(12.))
                    .hover(|style| style.bg(cx.palette().raised))
                    .child(div().min_w_0().truncate().child(link.label.clone()))
                    .child(icon("icons/external-link.svg", 12., cx.palette().faint))
                    .on_click(move |_, _, cx| cx.open_url(&url))
            })),
    )
}

/// Há quantos segundos.
fn age(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|then| (chrono::Utc::now() - then.to_utc()).num_seconds())
        .unwrap_or_default()
}

/// O que o provedor diz da obra, em linhas.
pub fn known(details: &Details, info: Option<&MediaType>, cx: &App) -> Option<Div> {
    let mut rows = vec![
        (copy::FORMAT.to_owned(), details.subtype.clone()),
        (copy::YEAR.to_owned(), details.year.map(|y| y.to_string())),
    ];
    if let Some(label) = &details.unit_group_label {
        // O grupo zero são os especiais, fora da sequência.
        let groups = details.unit_groups.iter().filter(|group| group.number > 0);
        let count = Some(groups.count()).filter(|count| *count > 0);
        rows.push((label.clone(), count.map(|count| count.to_string())));
    }
    if let Some(unit) = info.and_then(|info| info.resolved.progress_unit.clone()) {
        let total = details.total.filter(|total| *total > 0);
        rows.push((unit, total.map(number)));
    }
    let rows = rows
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?)));
    facts(copy::DETAILS, rows.collect(), cx)
}

/// Uma das notas, lado a lado: o número, e embaixo dele o que há a dizer.
pub fn score_box(
    label: impl Into<SharedString>,
    value: impl IntoElement,
    below: Option<AnyElement>,
    cx: &App,
) -> Div {
    block(cx)
        .flex_1()
        .min_w(px(128.))
        .px_3()
        .py_2()
        .gap_0p5()
        .child(heading(label, cx))
        .child(
            div()
                .h_8()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(value),
        )
        .children(below)
}

pub fn small(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(text.into())
}

/// A nota da pessoa e, se houver, a do provedor.
pub fn scores(yours: Div, details: Option<&Details>, cx: &App) -> Div {
    let theirs = details.and_then(|details| {
        let score = div()
            .flex()
            .items_center()
            .gap_1()
            .text_color(cx.palette().muted)
            .child(format!("{:.1}", details.score?))
            .child(small(copy::OUT_OF_TEN, cx));
        let votes = details.votes.map(|votes| small(copy::votes(votes), cx));
        Some(score_box(
            copy::provider_score(&details.provider.name),
            score,
            votes.map(IntoElement::into_any_element),
            cx,
        ))
    });
    div()
        .max_w(px(448.))
        .flex()
        .flex_wrap()
        .gap_2()
        .child(yours)
        .children(theirs)
}

pub struct Header<'a> {
    pub title: String,
    pub info: Option<&'a MediaType>,
    pub details: Option<&'a Details>,
    /// O provedor está demorando.
    pub slow: bool,
    /// O que falta não vai mais chegar.
    pub settled: bool,
    pub actions: Option<AnyElement>,
}

/// O nome da obra e o que ela é. Com a cópia guardada, a ressalva vem acima.
pub fn header(header: Header, cx: &App) -> Vec<Div> {
    let palette = cx.palette();
    let Header {
        title,
        info,
        details,
        slow,
        settled,
        actions,
    } = header;
    let saved = details.and_then(|details| details.snapshot.as_ref());
    let meta = details.map(|details| {
        let year = details.year.map(|year| year.to_string());
        let parts = [year, Some(copy::from(&details.provider.name))];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    });
    let synopsis = details.and_then(|details| details.synopsis.clone());
    let missing = (synopsis.is_none() && settled).then_some(copy::NO_SYNOPSIS);
    let saved = saved.map(|saved| {
        let text = copy::snapshot(&ago(age(&saved.fetched_at)), saved.reason);
        div().flex().child(
            div()
                .id("saved-copy")
                .role(Role::Label)
                .aria_label(text.clone())
                .min_w_0()
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(palette.line)
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(icon("icons/rotate-ccw-clock.svg", 12., palette.muted))
                .child(div().min_w_0().child(text))
                .test_support(),
        )
    });
    let kind = info.map(|info| {
        div()
            .h_6()
            .flex()
            .items_center()
            .gap_1p5()
            .px_2()
            .rounded(RADIUS_SM)
            .bg(palette.raised)
            .text_size(px(12.))
            .text_color(palette.muted)
            .child(icon(type_icon(Some(info)), 12., palette.muted))
            .child(info.resolved.name.clone())
    });
    let what = div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .children(kind)
                .children(meta.map(|meta| {
                    div()
                        .text_size(px(14.))
                        .text_color(palette.faint)
                        .child(meta)
                })),
        )
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .id("title-name")
                        .role(Role::Heading)
                        .aria_label(title.clone())
                        .min_w_0()
                        .text_size(px(24.))
                        .line_height(px(30.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title)
                        .test_support(),
                )
                .children(actions.map(|actions| div().flex_none().child(actions))),
        )
        .children(synopsis.map(|text| {
            div()
                .max_w(px(768.))
                .text_size(px(14.))
                .line_height(px(23.))
                .text_color(palette.muted)
                .child(text)
        }))
        .when(slow, |this| {
            this.child(div().max_w(px(768.)).flex().flex_col().gap_2().children(
                [1., 0.92, 0.6].map(|width| {
                    Skeleton::new()
                        .w(relative(width))
                        .h(px(14.))
                        .rounded(RADIUS_SM)
                }),
            ))
        })
        .children(missing.map(|text| {
            div()
                .text_size(px(14.))
                .italic()
                .text_color(palette.faint)
                .child(text)
        }));
    saved.into_iter().chain([what]).collect()
}
