//! As peças que mais de uma tela usa.
use crate::assets::icon;
use crate::copy::entry::CANCEL;
use crate::copy::library::{BACK, MENU, view};
use crate::prefs::ViewMode;
use crate::theme::{ActivePalette as _, DISABLED, RADIUS_LG, RADIUS_MD, RADIUS_SM};
use gpui_kit::base::ObservedElement;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::popover::PopoverState;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

/// Fora dos testes é só o `Stateful<Div>`.
pub type Pressable = ObservedElement<Stateful<Div>>;

/// O que se desenha sob o ponteiro quando é a própria peça que o segue.
pub struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Uma área que se aperta, com o mouse ou pelo teclado. O desenho é de quem usa.
pub fn pressable(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    cx: &App,
) -> Pressable {
    let (ink, surface) = (cx.palette().ink, cx.palette().surface);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .rounded(RADIUS_SM)
        .when(enabled, |this| {
            this.cursor_pointer()
                .tab_index(0)
                .focus_visible(move |style| style.shadow(ring(ink, surface)))
        })
        .when(!enabled, |this| this.opacity(DISABLED))
        .test_support()
}

/// O anel do foco pelo teclado. Ele vai por dentro: por fora, o GPUI pinta também o que
/// está atrás de uma peça sem fundo, e ela apareceria inteira acesa. O traço escuro é o
/// que se vê numa peça clara.
fn ring(ink: Hsla, surface: Hsla) -> Vec<BoxShadow> {
    [(surface, 4.), (ink, 2.)]
        .map(|(color, width)| BoxShadow {
            color,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(width),
            inset: true,
        })
        .into()
}

/// O que só aparece com o mouse em cima do grupo, com o foco do teclado dentro, ou
/// enquanto o painel que saiu dali está aberto. O `in_focus` do GPUI não serve: ele vale
/// para quem está dentro da peça com foco, e não para quem a contém.
#[derive(IntoElement)]
pub struct Revealed {
    id: ElementId,
    content: Stateful<Div>,
    held: bool,
}

pub fn revealed(id: impl Into<ElementId>, group: &'static str, held: bool) -> Revealed {
    let id = id.into();
    let content = div().id(id.clone()).when(!held, |this| {
        this.opacity(0.)
            .group_hover(group, |style| style.opacity(1.))
    });
    Revealed { id, content, held }
}

impl Styled for Revealed {
    fn style(&mut self) -> &mut StyleRefinement {
        self.content.style()
    }
}

impl InteractiveElement for Revealed {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.content.interactivity()
    }
}

impl ParentElement for Revealed {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(children);
    }
}

impl RenderOnce for Revealed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state(self.id, cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let reached = window.last_input_was_keyboard() && focus.contains_focused(window, cx);
        self.content
            .track_focus(&focus)
            .tab_stop(false)
            .when(self.held || reached, |this| this.opacity(1.))
    }
}

pub fn chip_tint(on: bool, cx: &App) -> Hsla {
    let palette = cx.palette();
    if on { palette.surface } else { palette.muted }
}

/// Uma opção que se liga. O tamanho é de quem usa.
pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let label = label.into();
    pressable(id, label.clone(), enabled, cx)
        .aria_toggled(on.into())
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .border_1()
        .border_color(if on { palette.ink } else { palette.line })
        .text_color(chip_tint(on, cx))
        .when(on, |this| this.bg(palette.ink))
        .when(!on && enabled, |this| {
            this.hover(|style| style.bg(palette.raised))
        })
        .child(div().min_w_0().truncate().child(label))
}

pub fn hint(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// A linha de um menu. Escolhida, ela tem o ✓ e não reage ao mouse.
pub fn menu_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let label = label.into();
    pressable(id, label.clone(), true, cx)
        .role(Role::MenuItemRadio)
        .aria_toggled(on.into())
        .w_full()
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(if on { palette.ink } else { palette.muted })
        .when(!on, |this| {
            this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
        })
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(on, |this| {
            this.child(icon("icons/check.svg", 14., palette.ink))
        })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Ready,
    Unavailable,
    /// Não tem volta.
    Destructive,
}

/// A linha de um menu que faz alguma coisa.
pub fn menu_item(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: &'static str,
    action: Action,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let (color, over, wash) = if action == Action::Destructive {
        (palette.danger, palette.danger, palette.danger.opacity(0.1))
    } else {
        (palette.muted, palette.ink, palette.raised)
    };
    let enabled = action != Action::Unavailable;
    pressable(id, label, enabled, cx)
        .role(Role::MenuItem)
        .w_full()
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(color)
        .when(enabled, |this| {
            this.hover(|style| style.bg(wash).text_color(over))
        })
        .child(icon(glyph, 15., color))
        .child(label)
}

/// Volta da lista que abriu no lugar da raiz do menu.
pub fn menu_back(cx: &App) -> Pressable {
    let palette = cx.palette();
    pressable("menu-back", BACK, true, cx)
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(palette.muted)
        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
        .child(icon("icons/chevron-left.svg", 14., palette.muted))
        .child(BACK)
}

/// Um recorte e o valor que ele tem, que abre a sua lista no lugar da raiz do menu.
pub fn menu_axis(
    id: &'static str,
    label: &'static str,
    value: impl Into<SharedString>,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let value = value.into();
    pressable(id, format!("{label}: {value}"), true, cx)
        .w_full()
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .hover(|style| style.bg(palette.raised))
        .child(div().flex_none().child(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(value),
        )
        .child(icon("icons/chevron-right.svg", 12., palette.muted))
}

/// Escolher fecha o menu.
pub fn choose<V: 'static>(
    screen: &Entity<V>,
    popover: &Entity<PopoverState>,
    apply: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (screen, popover) = (screen.clone(), popover.clone());
    move |_, window, cx| {
        popover.update(cx, |popover, cx| popover.dismiss(window, cx));
        screen.update(cx, |this, cx| apply(this, cx));
    }
}

pub fn menu_section(label: &'static str, cx: &App) -> Div {
    div()
        .px_2()
        .py_1()
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(label)
}

pub fn menu_separator(cx: &App) -> Div {
    div().my_1().h(px(1.)).bg(cx.palette().line)
}

/// Os modos de exibição lado a lado: o desenho de cada um já diz o que ele é.
pub fn view_modes<H: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    modes: &[ViewMode],
    current: ViewMode,
    choose: impl Fn(ViewMode) -> H,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .gap_1()
        .px_1()
        .children(modes.iter().map(|&value| {
            let (label, on) = (view(value), value == current);
            pressable(label, label, true, cx)
                .role(Role::MenuItemRadio)
                .aria_toggled(on.into())
                .size_9()
                .flex()
                .items_center()
                .justify_center()
                .tooltip(hint(label))
                .when(on, |this| this.bg(palette.ink))
                .when(!on, |this| this.hover(|style| style.bg(palette.raised)))
                .child(icon(value.icon(), 16., chip_tint(on, cx)))
                .on_click(choose(value))
        }))
}

/// O botão do menu de uma lista: por que ordem ela está, e em que modo.
pub fn sort_and_view(id: &'static str, sort: &'static str, view: ViewMode, cx: &App) -> Button {
    let palette = cx.palette();
    Button::new(id)
        .ghost()
        .flex_none()
        .accessibility_label(MENU)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(14.))
                .text_color(palette.muted)
                .child(sort)
                .child(icon(view.icon(), 16., palette.muted)),
        )
}

/// A largura do conteúdo a partir da qual o botão principal diz o que faz. Sem o
/// rótulo, ele cabe na menor janela.
pub const LABELS_MAIN: f32 = 600.;

/// A faixa de cima de uma lista: o nome da tela, quantos ela tem e a busca. O que se
/// faz com ela vem depois.
pub fn top(
    title: &'static str,
    count: Option<String>,
    search: &Entity<InputState>,
    label: &'static str,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .h(px(72.))
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_none()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .id("count")
                .flex_none()
                .text_size(px(14.))
                .text_color(palette.faint)
                .when_some(count, |this, count| {
                    this.role(Role::Label)
                        .aria_label(count.clone())
                        .child(count)
                })
                .test_support(),
        )
        .child(div().flex_1())
        .child(
            // Na janela estreita quem cede espaço é a busca.
            div().w(px(224.)).min_w(px(120.)).child(
                Input::new(search)
                    .id("search")
                    .aria_label(label)
                    .cleanable(true)
                    .prefix(icon("icons/search.svg", 15., palette.faint)),
            ),
        )
}

/// Quanto a digitação espera antes de virar busca.
pub const TYPING: Duration = Duration::from_millis(250);
/// O esqueleto só aparece se a resposta demorar, e aí fica o bastante para ser visto.
const SKELETON_AFTER: Duration = Duration::from_millis(200);
const SKELETON_FOR: Duration = Duration::from_millis(300);

/// Espera a resposta, com o esqueleto na tela enquanto `first` disser que não há outra
/// lista para mostrar.
pub async fn patiently<V: 'static, T: 'static>(
    view: &WeakEntity<V>,
    asking: Task<T>,
    first: fn(&V, &App) -> bool,
    skeleton: fn(&mut V) -> &mut bool,
    cx: &mut AsyncApp,
) -> T {
    let showing = view.update(cx, |_, cx| {
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SKELETON_AFTER).await;
            view.update(cx, |view, cx| {
                *skeleton(view) = first(view, cx);
                cx.notify();
            })
            .ok();
            cx.background_executor().timer(SKELETON_FOR).await;
        })
    });
    let answer = asking.await;
    let shown = view.update(cx, |view, _| *skeleton(view)).unwrap_or(false);
    if shown && let Ok(showing) = showing {
        showing.await;
    }
    view.update(cx, |view, _| *skeleton(view) = false).ok();
    answer
}

/// O cartão das telas de antes do app, com a marca e o que se faz nele.
pub fn panel(width: Pixels, title: &'static str, subtitle: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .w(width)
        .p_8()
        .flex()
        .flex_col()
        .gap_4()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(palette.line)
        .bg(palette.card)
        .child(
            div()
                .mb_4()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .text_center()
                .child(icon("brand.svg", 40., palette.accent))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(palette.muted)
                        .child(subtitle),
                ),
        )
}

/// Um destino da navegação, na coluna da esquerda.
pub fn destination(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    on: bool,
    cx: &App,
) -> Pressable {
    let color = destination_tint(on, cx);
    lit(id, label, on, cx)
        .px_3()
        .py_2()
        .gap_3()
        .child(icon(glyph, 18., color))
        .child(label)
}

/// O mesmo, na barra recolhida: o nome fica na dica e para quem não vê a tela.
pub fn compact_destination(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    on: bool,
    cx: &App,
) -> Pressable {
    lit(id, label, on, cx)
        .size_10()
        .justify_center()
        .tooltip(hint(label))
        .child(icon(glyph, 18., destination_tint(on, cx)))
}

fn destination_tint(on: bool, cx: &App) -> Hsla {
    let palette = cx.palette();
    if on { palette.surface } else { palette.muted }
}

fn lit(id: &'static str, label: &'static str, on: bool, cx: &App) -> Pressable {
    let palette = cx.palette();
    pressable(id, label, true, cx)
        .role(Role::Link)
        .aria_selected(on)
        .flex()
        .items_center()
        .rounded(RADIUS_MD)
        .text_size(px(14.))
        .text_color(destination_tint(on, cx))
        .when(on, |this| {
            this.bg(palette.ink).font_weight(FontWeight::MEDIUM)
        })
        .when(!on, |this| {
            this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
        })
}

/// Uma das opções lado a lado em que sempre há uma escolhida.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    pressable(id, label, true, cx)
        .aria_toggled(on.into())
        .h_7()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .text_size(px(12.))
        .text_color(if on { palette.surface } else { palette.muted })
        .when(on, |this| {
            this.bg(palette.ink).font_weight(FontWeight::MEDIUM)
        })
        .when(!on, |this| {
            this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
        })
}

pub fn segments(options: impl IntoIterator<Item = impl IntoElement>, cx: &App) -> Div {
    div().flex().child(
        div()
            .flex()
            .gap_0p5()
            .p_0p5()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(cx.palette().line)
            .children(options),
    )
}

/// O que explica um campo, embaixo dele.
pub fn fine_print(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(text.into())
}

/// Um campo de formulário, com o nome em cima.
pub fn field(label: impl Into<SharedString>, cx: &App) -> Div {
    div().flex().flex_col().gap_2().child(
        div()
            .text_size(px(12.))
            .text_color(cx.palette().muted)
            .child(label.into()),
    )
}

/// O que deu errado, dito no campo.
pub fn field_error<T: Into<SharedString>>(
    id: &'static str,
    text: T,
    cx: &App,
) -> impl IntoElement + use<T> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text.clone())
        .text_size(px(12.))
        .text_color(cx.palette().danger)
        .child(text)
        .test_support()
}

/// O que deu errado ao gravar um formulário.
pub fn alert(id: &'static str, text: &'static str, cx: &App) -> impl IntoElement + use<> {
    let danger = cx.palette().danger;
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text)
        .px_3()
        .py_2()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(danger.opacity(0.3))
        .bg(danger.opacity(0.1))
        .text_size(px(14.))
        .text_color(danger)
        .child(text)
        .test_support()
}

/// O quadro de uma tela sem o que listar: vazia, nada casa, erro.
pub fn notice(
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    outline: Hsla,
    cx: &App,
) -> Div {
    let title = title.into();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .px_6()
        .py(px(64.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(outline)
        .child(
            div()
                .id("notice")
                .role(Role::Status)
                .aria_label(title.clone())
                .text_center()
                .text_size(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(title)
                .test_support(),
        )
        .child(
            div()
                .max_w(px(384.))
                .text_center()
                .text_size(px(14.))
                .text_color(cx.palette().muted)
                .child(body.into()),
        )
}

/// A pergunta antes do que não tem volta.
pub struct Question<B = &'static str> {
    pub title: &'static str,
    pub body: B,
    pub confirm: &'static str,
}

pub fn confirm<B: Clone + Into<SharedString>>(
    question: &Question<B>,
    busy: bool,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(question.title),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(question.body.clone().into()),
        )
        .child(
            div()
                .mt_2()
                .flex()
                .justify_end()
                .gap_2()
                .text_size(px(12.))
                .child(
                    pressable("cancel", CANCEL, true, cx)
                        .px_2p5()
                        .py_1p5()
                        .text_color(palette.muted)
                        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                        .child(CANCEL)
                        .on_click(cancel),
                )
                .child(
                    pressable("confirm-remove", question.confirm, !busy, cx)
                        .px_2p5()
                        .py_1p5()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.danger)
                        .bg(palette.danger.opacity(0.1))
                        .child(question.confirm)
                        .when(!busy, |this| {
                            this.hover(|style| style.bg(palette.danger.opacity(0.2)))
                                .on_click(remove)
                        }),
                ),
        )
}
