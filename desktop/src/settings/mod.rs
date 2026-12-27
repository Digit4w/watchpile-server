//! `/settings`: um modo, e não mais uma tela. A coluna das seções toma o lugar da
//! navegação, e sair a devolve.
mod about;
mod account;
mod export;
mod media_types;
mod preferences;
mod storage;

use crate::assets::icon;
use crate::client::{Client, Failure};
use crate::copy::{error, settings as copy};
use crate::shell::SIDEBAR;
use crate::theme::ActivePalette as _;
use crate::widgets::{destination, notice, pressable};
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::User;

#[derive(Clone, Copy)]
pub enum Event {
    Closed,
    /// Mudou quais tipos se oferecem.
    Retyped,
    /// Não sobrou obra nenhuma.
    Emptied,
    LogOut,
    SignedOut,
}

/// Só entra aqui a seção que já existe neste app.
#[derive(Clone, Copy, PartialEq)]
pub enum Section {
    Account,
    Preferences,
    Export,
    MediaTypes,
    Storage,
    About,
}

const YOU: &[Section] = &[Section::Account, Section::Preferences, Section::Export];
/// O que é do servidor, e só o admin vê.
const INSTANCE: &[Section] = &[Section::MediaTypes, Section::Storage];

impl Section {
    fn icon(self) -> &'static str {
        match self {
            Self::Account => "icons/user-round.svg",
            Self::Preferences => "icons/sliders-horizontal.svg",
            Self::Export => "icons/upload.svg",
            Self::MediaTypes => "icons/shapes.svg",
            Self::Storage => "icons/hard-drive.svg",
            Self::About => "icons/info.svg",
        }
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
    mounted: Vec<Mounted>,
    scroll: ScrollHandle,
}

impl EventEmitter<Event> for Settings {}

impl Settings {
    pub fn new(client: Client, user: User) -> Self {
        Self {
            client,
            user,
            section: Section::Account,
            mounted: Vec::new(),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.show(Section::Account, cx);
    }

    fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        let known = self.mounted.iter().position(|open| open.section == section);
        let at = known.unwrap_or_else(|| {
            let mounted = self.mount(section, cx);
            self.mounted.push(mounted);
            self.mounted.len() - 1
        });
        self.section = section;
        self.scroll.set_offset(point(px(0.), px(0.)));
        (self.mounted[at].load)(cx);
        cx.notify();
    }

    fn mount(&self, section: Section, cx: &mut Context<Self>) -> Mounted {
        fn mounted<V: Panel>(
            section: Section,
            view: &Entity<V>,
            cx: &mut Context<Settings>,
        ) -> Mounted {
            let panel = view.clone();
            Mounted {
                section,
                view: view.clone().into(),
                load: Box::new(move |cx| panel.update(cx, |panel, cx| panel.load(cx))),
                _listening: cx.subscribe(view, |_, _, event: &Event, cx| cx.emit(*event)),
            }
        }
        let client = self.client.clone();
        match section {
            Section::Account => {
                let user = self.user.clone();
                mounted(
                    section,
                    &cx.new(|_| account::Account::new(client, user)),
                    cx,
                )
            }
            Section::Preferences => mounted(
                section,
                &cx.new(|_| preferences::Preferences::new(client)),
                cx,
            ),
            Section::Export => mounted(section, &cx.new(|_| export::Export::new(client)), cx),
            Section::MediaTypes => mounted(
                section,
                &cx.new(|_| media_types::MediaTypes::new(client)),
                cx,
            ),
            Section::Storage => mounted(section, &cx.new(|_| storage::Storage::new(client)), cx),
            Section::About => mounted(section, &cx.new(|_| about::About::new(client)), cx),
        }
    }

    fn item(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = copy::section(section);
        destination(label, label, section.icon(), self.section == section, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.show(section, cx)))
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
            .child(div().flex().flex_col().gap_6().children(groups))
            .child(div().flex_1())
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(palette.line)
                    .child(self.item(Section::About, cx)),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self
            .mounted
            .iter()
            .find(|open| open.section == self.section)
            .map(|open| open.view.clone());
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
                        .child(div().p_8().child(div().max_w(px(768.)).children(shown))),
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
