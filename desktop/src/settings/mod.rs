//! `/settings`: um modo, e não mais uma tela. A coluna das seções toma o lugar da
//! navegação, e sair a devolve.
mod about;
mod account;
mod export;
mod import;
mod logs;
mod media_types;
mod network;
mod preferences;
mod providers;
mod saving;
mod storage;
mod updates;

use crate::assets::icon;
use crate::client::{Client, Failure};
use crate::copy::{error, settings as copy};
use crate::shell::SIDEBAR;
use crate::theme::ActivePalette as _;
use crate::widgets::{destination, fine_print, notice, pressable};
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Obstacle, User};

#[derive(Clone, Copy)]
pub enum Event {
    Closed,
    /// Mudou quais tipos se oferecem, ou quem os serve.
    Retyped,
    /// Um provedor ganhou ou perdeu uma chave.
    Configured,
    /// Mudou o que se sabe da versão nova.
    Checked,
    /// Um trabalho do servidor mudou as obras.
    Imported,
    /// Não sobrou obra nenhuma.
    Emptied,
    /// O que falta aqui se resolve em outra seção.
    Show(Section),
    LogOut,
    SignedOut,
}

/// Só entra aqui a seção que já existe neste app.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Account,
    Preferences,
    Import,
    Export,
    MediaTypes,
    Providers,
    Network,
    Storage,
    Logs,
    Updates,
    About,
}

const YOU: &[Section] = &[
    Section::Account,
    Section::Preferences,
    Section::Import,
    Section::Export,
];
/// O que é do servidor, e só o admin vê.
const INSTANCE: &[Section] = &[
    Section::MediaTypes,
    Section::Providers,
    Section::Network,
    Section::Storage,
    Section::Logs,
    Section::Updates,
];

impl Section {
    fn icon(self) -> &'static str {
        match self {
            Self::Account => "icons/user-round.svg",
            Self::Preferences => "icons/sliders-horizontal.svg",
            Self::Import => "icons/download.svg",
            Self::Export => "icons/upload.svg",
            Self::MediaTypes => "icons/shapes.svg",
            Self::Providers => "icons/share-2.svg",
            Self::Network => "icons/wifi.svg",
            Self::Storage => "icons/hard-drive.svg",
            Self::Logs => "icons/scroll-text.svg",
            Self::Updates => "icons/circle-arrow-up.svg",
            Self::About => "icons/info.svg",
        }
    }
}

/// Onde o admin resolve o que impediu uma busca. O que se espera passar não tem onde.
pub fn remedy(obstacle: Obstacle) -> Option<Section> {
    match obstacle {
        Obstacle::NoProvider => Some(Section::MediaTypes),
        Obstacle::NotConfigured | Obstacle::ProviderRefused => Some(Section::Providers),
        _ => None,
    }
}

/// O que uma seção mostra. Ela continua viva depois de sair da frente: uma escrita que
/// estava no ar ainda tem a quem responder.
trait Panel: Render + EventEmitter<Event> {
    /// Veio à frente.
    fn load(&mut self, cx: &mut Context<Self>);
}

struct Mounted {
    section: Section,
    view: AnyView,
    load: Box<dyn Fn(&mut App)>,
    _listening: Subscription,
}

pub struct Settings {
    client: Client,
    user: User,
    section: Section,
    /// Onde abrir da próxima vez, quando quem mandou para cá já sabe.
    next: Option<Section>,
    /// Quantos provedores em uso pedem alguma coisa.
    pending: usize,
    mounted: Vec<Mounted>,
    scroll: ScrollHandle,
    /// A coluna, que numa janela baixa também rola.
    sections: ScrollHandle,
}

impl EventEmitter<Event> for Settings {}

impl Settings {
    pub fn new(client: Client, user: User) -> Self {
        Self {
            client,
            user,
            section: Section::Account,
            next: None,
            pending: 0,
            mounted: Vec::new(),
            scroll: ScrollHandle::new(),
            sections: ScrollHandle::new(),
        }
    }

    pub fn aim(&mut self, section: Section) {
        self.next = Some(section);
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let section = self.next.take().unwrap_or(Section::Account);
        self.lead(section, window, cx);
        self.count(cx);
    }

    /// Mostra uma seção que não se escolheu na coluna, e que pode estar fora da vista.
    fn lead(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        let group = usize::from(INSTANCE.contains(&section));
        self.sections.scroll_to_item(group);
        self.show(section, window, cx);
    }

    /// Sem resposta fica o número que já estava.
    fn count(&self, cx: &mut Context<Self>) {
        // Quem não é admin não tem como resolver.
        if !self.user.is_admin {
            return;
        }
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.provider_settings() });
        cx.spawn(async move |this, cx| {
            if let Ok(providers) = asking.await {
                this.update(cx, |this, cx| {
                    this.pending = providers::pending(&providers);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Saiu da frente. O log não espera ninguém: ele pergunta por linha nova enquanto
    /// existe, e na volta começa do fim.
    pub fn leave(&mut self) {
        self.mounted.retain(|open| open.section != Section::Logs);
    }

    fn show(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        if section != self.section {
            self.leave();
        }
        let known = self.mounted.iter().position(|open| open.section == section);
        let at = known.unwrap_or_else(|| {
            let mounted = self.mount(section, window, cx);
            self.mounted.push(mounted);
            self.mounted.len() - 1
        });
        self.section = section;
        self.scroll.set_offset(point(px(0.), px(0.)));
        (self.mounted[at].load)(cx);
        cx.notify();
    }

    fn mount(&self, section: Section, window: &mut Window, cx: &mut Context<Self>) -> Mounted {
        fn mounted<V: Panel>(
            section: Section,
            view: &Entity<V>,
            window: &mut Window,
            cx: &mut Context<Settings>,
        ) -> Mounted {
            let panel = view.clone();
            Mounted {
                section,
                view: view.clone().into(),
                load: Box::new(move |cx| panel.update(cx, |panel, cx| panel.load(cx))),
                _listening: cx.subscribe_in(view, window, |this, _, event, window, cx| {
                    match event {
                        Event::Show(section) => return this.lead(*section, window, cx),
                        Event::Retyped | Event::Configured => this.count(cx),
                        _ => {}
                    }
                    cx.emit(*event);
                }),
            }
        }
        let client = self.client.clone();
        match section {
            Section::Account => {
                let user = self.user.clone();
                mounted(
                    section,
                    &cx.new(|_| account::Account::new(client, user)),
                    window,
                    cx,
                )
            }
            Section::Preferences => mounted(
                section,
                &cx.new(|_| preferences::Preferences::new(client)),
                window,
                cx,
            ),
            Section::Import => {
                let view = cx.new(|cx| import::Import::new(client, window, cx));
                mounted(section, &view, window, cx)
            }
            Section::Export => mounted(
                section,
                &cx.new(|_| export::Export::new(client)),
                window,
                cx,
            ),
            Section::MediaTypes => mounted(
                section,
                &cx.new(|_| media_types::MediaTypes::new(client)),
                window,
                cx,
            ),
            Section::Providers => mounted(
                section,
                &cx.new(|_| providers::Providers::new(client)),
                window,
                cx,
            ),
            Section::Network => mounted(
                section,
                &cx.new(|_| network::Network::new(client)),
                window,
                cx,
            ),
            Section::Storage => mounted(
                section,
                &cx.new(|_| storage::Storage::new(client)),
                window,
                cx,
            ),
            Section::Logs => mounted(section, &cx.new(|_| logs::Logs::new(client)), window, cx),
            Section::Updates => mounted(
                section,
                &cx.new(|_| updates::Updates::new(client)),
                window,
                cx,
            ),
            Section::About => mounted(section, &cx.new(|_| about::About::new(client)), window, cx),
        }
    }

    fn item(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = copy::section(section);
        let on = self.section == section;
        let pending =
            Some(self.pending).filter(|count| section == Section::Providers && *count > 0);
        destination(label, label, section.icon(), on, cx)
            .when_some(pending, |this, count| {
                this.aria_label(copy::pending(label, count))
                    .child(div().flex_1())
                    .child(badge(count, on, cx))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.show(section, window, cx)))
    }

    fn column(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let exit = pressable("leave-settings", copy::BACK, true, cx)
            .role(Role::Link)
            .mb_4()
            .p_2()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|style| style.bg(palette.raised))
            .child(icon("icons/chevron-left.svg", 18., palette.muted))
            .child(copy::TITLE)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Closed)));
        let mut groups = vec![(copy::YOU, YOU)];
        if self.user.is_admin {
            groups.push((copy::INSTANCE, INSTANCE));
        }
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(label, sections)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_3()
                            .pb_1()
                            .text_size(px(12.))
                            .text_color(palette.faint)
                            .child(label),
                    )
                    .children(sections.iter().map(|section| self.item(*section, cx)))
            })
            .collect();
        div()
            .w(SIDEBAR)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .p_4()
            .border_r_1()
            .border_color(palette.line)
            .bg(palette.card)
            .child(exit)
            .child(
                // Numa janela baixa as seções não cabem, e a saída e a última ficam.
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // A barra fica na margem, e não em cima do número de uma seção.
                    .mr(px(-16.))
                    .child(
                        div()
                            .id("sections")
                            .size_full()
                            .pr_4()
                            .overflow_y_scroll()
                            .track_scroll(&self.sections)
                            .flex()
                            .flex_col()
                            .gap_6()
                            .children(groups),
                    )
                    .vertical_scrollbar(&self.sections),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(palette.line)
                    .child(self.item(Section::About, cx)),
            )
    }
}

/// Quantas coisas a seção pede. Dentro dela a cor não tem mais a quem chamar, e o número
/// fica.
fn badge(count: usize, on: bool, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .h_5()
        .min_w_5()
        .px_1p5()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(if on {
            palette.surface.opacity(0.2)
        } else {
            palette.warning
        })
        .text_size(px(11.))
        .line_height(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.surface)
        .child(count.to_string())
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self
            .mounted
            .iter()
            .find(|open| open.section == self.section)
            .map(|open| open.view.clone());
        // A caixa do log ocupa a altura que sobra, e só ela rola.
        let fills = self.section == Section::Logs;
        let page = div()
            .max_w(px(768.))
            .when(fills, |this| this.flex_grow(1.).flex().flex_col())
            .children(shown);
        div().size_full().flex().child(self.column(cx)).child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id("settings")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(
                            div()
                                .p_8()
                                .when(fills, |this| this.min_h_full().flex().flex_col())
                                .child(page),
                        ),
                )
                .vertical_scrollbar(&self.scroll),
        )
    }
}

/// O que uma linha de texto comporta sem se perder a linha seguinte.
const PROSE: Pixels = px(560.);

fn header(section: Section, body: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .mb_6()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(icon(section.icon(), 18., palette.muted))
                .child(copy::section(section)),
        )
        .child(
            div()
                .mt_1()
                .max_w(PROSE)
                .text_size(px(14.))
                .text_color(palette.muted)
                .child(body),
        )
}

/// Uma linha que só se lê. A primeira não tem divisória em cima.
fn fact<T: Into<SharedString>>(
    label: &'static str,
    value: T,
    body: Option<&'static str>,
    first: bool,
    cx: &App,
) -> impl IntoElement + use<T> {
    let palette = cx.palette();
    let value = value.into();
    div()
        .py_4()
        .flex()
        .flex_col()
        .gap_1()
        .text_size(px(14.))
        .map(|this| {
            if first {
                this.pt_0()
            } else {
                divided(this, cx)
            }
        })
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(label),
        )
        .child(
            div()
                .id(label)
                .role(Role::Label)
                .aria_label(value.clone())
                .child(value)
                .test_support(),
        )
        .children(body.map(|body| div().max_w(PROSE).text_color(palette.muted).child(body)))
}

fn divided(row: Div, cx: &App) -> Div {
    row.border_t_1().border_color(cx.palette().line)
}

/// Uma linha com o que ela é de um lado e o que se faz com ela do outro.
fn row(text: Div, action: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap_4()
        .child(text.flex_1().min_w_0())
        .child(div().flex_none().child(action))
}

fn described(title: &'static str, body: &'static str, cx: &App) -> Div {
    div()
        .text_size(px(14.))
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(
            div()
                .mt_1()
                .max_w(PROSE)
                .text_color(cx.palette().muted)
                .child(body),
        )
}

/// O que a linha diz de si agora: quanto ocupa, quantas são, o que acabou de acontecer.
fn status<T: Into<SharedString>>(id: &'static str, text: T, cx: &App) -> impl IntoElement + use<T> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Status)
        .aria_label(text.clone())
        .mt_1()
        .max_w(PROSE)
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(text)
        .test_support()
}

/// A largura das folhas que uma linha abre.
const SHEET: Pixels = px(352.);

/// O que uma folha diz antes dos campos.
fn intro(body: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(14.))
        .text_color(cx.palette().muted)
        .child(body.into())
}

fn toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    body: Option<&'static str>,
    on: bool,
    cx: &App,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let label = label.into();
    div()
        .flex()
        .items_start()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_size(px(14.)).child(label.clone()))
                .children(body.map(|body| fine_print(body, cx))),
        )
        .child(
            Switch::new(id)
                .accessibility_label(label)
                .checked(on)
                .on_click(change),
        )
}

/// A seção que não se pôde ler.
fn unreadable<V: Panel>(cx: &mut Context<V>) -> Div {
    let outline = cx.palette().danger.opacity(0.4);
    notice(error::TITLE, error::BODY, outline, cx).child(
        Button::new("retry")
            .outline()
            .label(error::RETRY)
            .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
    )
}

/// Avisa que a sessão acabou, se foi isso.
fn signed_out<V: Panel>(failure: &Failure, cx: &mut Context<V>) {
    if matches!(failure, Failure::Refused(401)) {
        cx.emit(Event::SignedOut);
    }
}

#[cfg(test)]
mod tests {
    use super::{Obstacle, Section, remedy};

    #[test]
    fn only_what_can_be_solved_has_somewhere_to_go() {
        use Obstacle::*;
        assert_eq!(remedy(NoProvider), Some(Section::MediaTypes));
        for obstacle in [NotConfigured, ProviderRefused] {
            assert_eq!(remedy(obstacle), Some(Section::Providers));
        }
        for obstacle in [ProviderDown, RateLimited, Unreachable] {
            assert_eq!(remedy(obstacle), None);
        }
    }
}
