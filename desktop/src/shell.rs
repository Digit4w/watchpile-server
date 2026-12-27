//! O que fica em volta das telas: a navegação e a conta.
use crate::assets::icon;
use crate::client::Client;
use crate::copy::{account, app, nav};
use crate::home::{self, Home};
use crate::library::title::{self, Found, Title, found};
use crate::library::{self, Library};
use crate::notifications::{self, Bell, Notices};
use crate::piles::page::{self, PilePage};
use crate::piles::{self, Piles, Pins};
use crate::prefs::Prefs;
use crate::search::{self, Search};
use crate::settings::{self, Section, Settings};
use crate::theme::ActivePalette as _;
use crate::widgets::{compact_destination, destination, hint, pressable};
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Entry, MediaType, PileWithDetails, Relation, User};

pub const SIDEBAR: Pixels = px(240.);
/// A barra recolhida, só com os ícones.
const RAIL: Pixels = px(64.);
/// O que cada tela deixa em volta do que mostra.
pub const PADDING: f32 = 32.;
/// A alça que recolhe a barra, que fica metade para fora dela.
const HANDLE: Pixels = px(24.);

/// Se a barra está recolhida. Quem mostra uma grade precisa saber o que sobra.
#[derive(Clone, Copy)]
struct Collapsed(bool);

impl Global for Collapsed {}

pub fn collapsed(cx: &App) -> bool {
    cx.try_global::<Collapsed>().is_some_and(|state| state.0)
}

fn sidebar_width(cx: &App) -> Pixels {
    if collapsed(cx) { RAIL } else { SIDEBAR }
}

/// A largura que sobra para uma tela, sem o que ela deixa dos lados.
pub fn room(window: &Window, cx: &App) -> f32 {
    f32::from(window.viewport_size().width - sidebar_width(cx)) - PADDING * 2.
}

pub struct LoggedOut;

pub struct Shell {
    client: Client,
    user: User,
    place: Place,
    home: Entity<Home>,
    library: Entity<Library>,
    piles: Entity<Piles>,
    search: Entity<Search>,
    pins: Entity<Pins>,
    bell: Entity<Bell>,
    notices: Entity<Notices>,
    settings: Entity<Settings>,
    /// As telas abertas por cima do lugar, que guarda onde a pessoa estava. De uma se
    /// passa a outra, e cada uma volta para a de trás.
    pages: Vec<(Page, Subscription)>,
    types: Vec<MediaType>,
    /// O mouse está em cima da barra, e a alça aparece.
    near: bool,
    _places: [Subscription; 8],
}

/// Aonde a navegação leva.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Home,
    Library,
    Piles,
    Search,
    Notifications,
    /// Troca a coluna da esquerda pela das seções.
    Settings,
}

enum Page {
    Pile(Entity<PilePage>),
    Title(Entity<Title>),
    Found(Entity<Found>),
}

impl Page {
    fn rest(&self, cx: &mut App) {
        match self {
            Self::Pile(pile) => pile.update(cx, |pile, cx| pile.rest(cx)),
            Self::Title(title) => title.update(cx, |title, cx| title.rest(cx)),
            Self::Found(found) => found.update(cx, |found, cx| found.rest(cx)),
        }
    }

    fn resume(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Pile(pile) => pile.update(cx, |pile, cx| pile.resume(cx)),
            Self::Title(title) => title.update(cx, |title, cx| title.resume(window, cx)),
            Self::Found(found) => found.update(cx, |found, cx| found.resume(cx)),
        }
    }
}

impl EventEmitter<LoggedOut> for Shell {}

impl Shell {
    pub fn new(client: Client, user: User, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = cx.new(|cx| Library::new(client.clone(), window, cx));
        let home = cx.new(|_| Home::new(client.clone()));
        let piles = cx.new(|cx| Piles::new(client.clone(), window, cx));
        let from_piles =
            cx.subscribe_in(&piles, window, |this, _, event, window, cx| match event {
                piles::Event::SignedOut => cx.emit(LoggedOut),
                piles::Event::Open(pile) => this.open_pile(pile.as_ref().clone(), window, cx),
                piles::Event::Changed => this.repin(cx),
            });
        let pins = cx.new(|cx| Pins::new(client.clone(), cx));
        let from_pins = cx.subscribe_in(&pins, window, |this, _, piles::Open(pile), window, cx| {
            this.open_pinned(pile, window, cx);
        });
        let from_home = cx.subscribe_in(&home, window, |this, _, event, window, cx| {
            this.library.update(cx, |library, cx| match event {
                home::Event::Changed(entry) => library.replace(entry.as_ref().clone(), cx),
                home::Event::Cover(id) => library.forget_cover(*id, cx),
                home::Event::Removed(id) => library.forget(*id, cx),
                home::Event::SignedOut | home::Event::Open(..) => {}
            });
            match event {
                home::Event::SignedOut => cx.emit(LoggedOut),
                home::Event::Open(entry, types) => {
                    this.types = types.clone();
                    this.visit(entry.as_ref().clone(), window, cx);
                }
                _ => {}
            }
        });
        let from_library =
            cx.subscribe_in(&library, window, |this, _, event, window, cx| match event {
                library::Event::SignedOut => cx.emit(LoggedOut),
                library::Event::Open(entry, types) => {
                    this.types = types.clone();
                    this.visit(entry.as_ref().clone(), window, cx);
                }
            });
        let search = cx.new(|cx| Search::new(client.clone(), user.is_admin, window, cx));
        let from_search =
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                search::Event::SignedOut => cx.emit(LoggedOut),
                search::Event::Open(title, types) => {
                    this.types.clone_from(types);
                    this.look(title.as_ref().clone(), window, cx);
                }
                search::Event::Owned(entry, types) => {
                    this.types.clone_from(types);
                    this.visit(entry.as_ref().clone(), window, cx);
                }
                search::Event::SetUp(section) => this.set_up(*section, window, cx),
                search::Event::Added => this.library.update(cx, |library, cx| library.added(cx)),
                search::Event::Library(term) => {
                    this.go(Place::Library, window, cx);
                    this.library
                        .update(cx, |library, cx| library.look_for(term, window, cx));
                }
            });
        let bell = cx.new(|cx| Bell::new(client.clone(), window, cx));
        let notices = cx.new(|cx| Notices::new(client.clone(), bell.clone(), user.is_admin, cx));
        let from_bell = cx.subscribe_in(&bell, window, |this, _, event, window, cx| match event {
            notifications::Event::SeeAll => this.go(Place::Notifications, window, cx),
            notifications::Event::SetUp(section) => this.set_up(*section, window, cx),
            notifications::Event::SignedOut => cx.emit(LoggedOut),
            _ => {}
        });
        let from_notices =
            cx.subscribe_in(&notices, window, |this, _, event, window, cx| match event {
                notifications::Event::SetUp(section) => this.set_up(*section, window, cx),
                notifications::Event::SignedOut => cx.emit(LoggedOut),
                _ => {}
            });
        let settings = cx.new(|_| Settings::new(client.clone(), user.clone()));
        let from_settings =
            cx.subscribe_in(
                &settings,
                window,
                |this, _, event, window, cx| match event {
                    settings::Event::Closed => this.go(Place::Home, window, cx),
                    settings::Event::Retyped => {
                        this.library.update(cx, |library, cx| library.renew(cx));
                        this.bell.update(cx, |bell, cx| bell.count(cx));
                    }
                    settings::Event::Configured | settings::Event::Checked => {
                        this.bell.update(cx, |bell, cx| bell.count(cx));
                    }
                    settings::Event::Imported => {
                        this.library.update(cx, |library, cx| library.restock(cx));
                        if this.place == Place::Home {
                            this.home.update(cx, |home, cx| home.load(cx));
                        }
                        this.bell.update(cx, |bell, cx| bell.count(cx));
                    }
                    settings::Event::Emptied => {
                        this.library
                            .update(cx, |library, cx| library.look_for("", window, cx));
                        this.repin(cx);
                    }
                    // As configurações o resolvem entre elas.
                    settings::Event::Show(_) => {}
                    settings::Event::LogOut => this.log_out(cx),
                    settings::Event::SignedOut => cx.emit(LoggedOut),
                },
            );
        cx.set_global(Collapsed(Prefs::load(&client.data_dir).sidebar_collapsed));
        home.update(cx, |home, cx| home.load(cx));
        Self {
            client,
            user,
            place: Place::Home,
            home,
            library,
            piles,
            search,
            pins,
            bell,
            notices,
            settings,
            pages: Vec::new(),
            types: Vec::new(),
            near: false,
            _places: [
                from_home,
                from_library,
                from_piles,
                from_pins,
                from_search,
                from_bell,
                from_notices,
                from_settings,
            ],
        }
    }

    fn open_pile(&mut self, pile: PileWithDetails, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let page = cx.new(|cx| PilePage::new(client, pile, window, cx));
        let listening = cx.subscribe_in(&page, window, |this, _, event, window, cx| {
            this.library.update(cx, |library, cx| match event {
                page::Event::Changed(entry) => library.replace(entry.as_ref().clone(), cx),
                page::Event::Cover(id) => library.forget_cover(*id, cx),
                page::Event::Removed(id) => library.forget(*id, cx),
                _ => {}
            });
            match event {
                page::Event::SignedOut => cx.emit(LoggedOut),
                page::Event::Edited => this.repin(cx),
                page::Event::Closed => this.back(window, cx),
                page::Event::Open(entry, types) => {
                    this.types = types.clone();
                    this.visit(entry.as_ref().clone(), window, cx);
                }
                _ => {}
            }
        });
        self.push(Page::Pile(page), listening, cx);
    }

    /// Uma pilha fixada se abre de qualquer lugar, e dela se volta para as pilhas.
    fn open_pinned(&mut self, pile: &PileWithDetails, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((Page::Pile(open), _)) = self.pages.last()
            && open.read(cx).id() == pile.pile.id
        {
            return;
        }
        self.go(Place::Piles, window, cx);
        // A obra que estava aberta ainda vai avisar que se fecha.
        let pile = pile.clone();
        cx.defer_in(window, move |this, window, cx| {
            this.open_pile(pile, window, cx);
        });
    }

    fn repin(&self, cx: &mut Context<Self>) {
        self.pins.update(cx, |pins, cx| pins.load(cx));
    }

    fn visit(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let (client, types) = (self.client.clone(), self.types.clone());
        let is_admin = self.user.is_admin;
        let title = cx.new(|cx| Title::new(client, is_admin, entry, types, window, cx));
        let listening = cx.subscribe_in(&title, window, |this, _, event, window, cx| {
            this.library.update(cx, |library, cx| match event {
                title::Event::Changed(entry) => library.replace(entry.as_ref().clone(), cx),
                title::Event::Cover(id) => library.forget_cover(*id, cx),
                title::Event::Removed(id) => library.forget(*id, cx),
                _ => {}
            });
            match event {
                title::Event::Cover(id) => {
                    this.home.update(cx, |home, cx| home.forget_cover(*id, cx));
                }
                title::Event::Closed => this.back(window, cx),
                title::Event::Home => {
                    this.pages.clear();
                    this.settle(window, cx);
                }
                title::Event::Related(title) => this.look(title.as_ref().clone(), window, cx),
                title::Event::Owned(entry) => this.visit(entry.as_ref().clone(), window, cx),
                title::Event::SetUp(section) => this.set_up(*section, window, cx),
                title::Event::SignedOut => cx.emit(LoggedOut),
                _ => {}
            }
            cx.notify();
        });
        self.push(Page::Title(title), listening, cx);
    }

    fn look(&mut self, title: Relation, window: &mut Window, cx: &mut Context<Self>) {
        let (client, types) = (self.client.clone(), self.types.clone());
        let found = cx.new(|cx| Found::new(client, title, types, cx));
        let listening = cx.subscribe_in(&found, window, |this, _, event, window, cx| match event {
            found::Event::Closed => this.back(window, cx),
            found::Event::Added(entry) => {
                this.library.update(cx, |library, cx| library.added(cx));
                this.close(window, cx);
                this.visit(entry.as_ref().clone(), window, cx);
            }
            found::Event::Owned(entry) => this.visit(entry.as_ref().clone(), window, cx),
            found::Event::Related(title) => this.look(title.as_ref().clone(), window, cx),
            found::Event::SignedOut => cx.emit(LoggedOut),
        });
        self.push(Page::Found(found), listening, cx);
    }

    fn push(&mut self, page: Page, listening: Subscription, cx: &mut Context<Self>) {
        if let Some((covered, _)) = self.pages.last() {
            covered.rest(cx);
        }
        self.pages.push((page, listening));
        self.repin(cx);
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        if let Some((page, _)) = self.pages.last() {
            page.resume(window, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((page, _)) = self.pages.pop() {
            page.rest(cx);
        }
        self.settle(window, cx);
        self.repin(cx);
        cx.notify();
    }

    /// Um lugar voltou à vista, e o que se fez fora dele pode ter mudado o que ele
    /// mostra. A biblioteca é avisada na hora.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages.is_empty() {
            return;
        }
        match self.place {
            Place::Home => self.home.update(cx, |home, cx| home.load(cx)),
            Place::Piles => self.piles.update(cx, |piles, cx| piles.load(cx)),
            Place::Search => self.search.update(cx, |search, cx| search.load(cx)),
            Place::Notifications => self.notices.update(cx, |notices, cx| notices.load(cx)),
            Place::Settings => self
                .settings
                .update(cx, |settings, cx| settings.open(window, cx)),
            Place::Library => {}
        }
    }

    fn go(&mut self, to: Place, window: &mut Window, cx: &mut Context<Self>) {
        if self.place != to {
            match self.place {
                Place::Home => self.home.update(cx, |home, cx| home.rest(window, cx)),
                Place::Library => self
                    .library
                    .update(cx, |library, cx| library.rest(window, cx)),
                Place::Piles => self.piles.update(cx, |piles, cx| piles.rest(window, cx)),
                Place::Search => self.search.update(cx, |search, cx| search.rest(cx)),
                Place::Settings => self.settings.update(cx, |settings, _| settings.leave()),
                Place::Notifications => {}
            }
            self.place = to;
        }
        // As de trás já se gravaram quando saíram da frente.
        let covered = self.pages.len().saturating_sub(1);
        self.pages.drain(..covered);
        match self.pages.first() {
            Some((Page::Title(title), _)) => title.update(cx, |title, cx| title.leave(cx)),
            Some((Page::Pile(_) | Page::Found(_), _)) => self.close(window, cx),
            None => self.settle(window, cx),
        }
        self.repin(cx);
        cx.notify();
    }

    /// Direto para a seção que resolve o que se acabou de ler.
    fn set_up(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, _| settings.aim(section));
        self.go(Place::Settings, window, cx);
    }

    fn log_out(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let leaving = cx.background_spawn(async move { client.log_out() });
        cx.spawn(async move |this, cx| {
            if leaving.await.is_ok() {
                this.update(cx, |_, cx| cx.emit(LoggedOut)).ok();
            }
        })
        .detach();
    }

    fn collapse(&mut self, cx: &mut Context<Self>) {
        let next = !collapsed(cx);
        cx.set_global(Collapsed(next));
        Prefs::change(&self.client.data_dir, |prefs| {
            prefs.sidebar_collapsed = next;
        });
        cx.notify();
    }

    /// Na borda, que é o que se move. Recolhida, ela é o caminho de volta e não some.
    fn handle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let closed = collapsed(cx);
        let (label, glyph) = if closed {
            (nav::EXPAND, "icons/chevron-right.svg")
        } else {
            (nav::COLLAPSE, "icons/chevron-left.svg")
        };
        let shown = closed || self.near;
        pressable("collapse-sidebar", label, true, cx)
            .absolute()
            .top_4()
            .left(sidebar_width(cx) - HANDLE / 2.)
            .size(HANDLE)
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(palette.line)
            .bg(palette.card)
            .occlude()
            .tooltip(hint(label))
            .when(!shown, |this| this.opacity(0.))
            .hover(|style| style.opacity(1.).bg(palette.raised))
            .focus_visible(|style| style.opacity(1.))
            .child(icon(glyph, 14., palette.muted))
            .on_click(cx.listener(|this, _, _, cx| this.collapse(cx)))
    }

    fn account(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let closed = collapsed(cx);
        let username = self.user.username.clone();
        let shell = cx.entity();
        let role = if self.user.is_admin {
            account::ADMIN
        } else {
            account::MEMBER
        };
        let initial = self.user.username.chars().next();
        let line = |size: f32, color: Hsla, text: String| {
            div()
                .truncate()
                .text_size(px(size))
                .line_height(px(size + 6.))
                .text_color(color)
                .child(text)
        };
        let avatar = div()
            .size_8()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(palette.raised)
            .text_size(px(12.))
            .text_color(palette.muted)
            .children(initial.map(|letter| letter.to_uppercase().to_string()));
        let button = Button::new("account")
            .ghost()
            .accessibility_label(account::MENU);
        let button = if closed {
            button
                .size_10()
                .p_0()
                .tooltip(username.clone())
                .child(avatar)
        } else {
            button.w_full().h(px(52.)).px_2().child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(line(14., palette.ink, username.clone()))
                            .child(line(12., palette.faint, role.to_owned())),
                    )
                    .child(icon("icons/chevrons-up-down.svg", 14., palette.faint)),
            )
        };
        button.dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            let shell = shell.clone();
            menu.min_w(px(208.))
                // Recolhida, a barra só mostra a inicial.
                .when(closed, |menu| menu.label(username.clone()))
                .item(
                    PopupMenuItem::new(account::LOG_OUT)
                        .icon(Icon::empty().path("log-out.svg"))
                        .on_click(move |_, _, cx| shell.update(cx, |this, cx| this.log_out(cx))),
                )
        })
    }

    fn destination(
        &self,
        (to, id, label, glyph): (Place, &'static str, &'static str, &'static str),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let on = self.place == to;
        let item = if collapsed(cx) {
            compact_destination(id, label, glyph, on, cx)
        } else {
            destination(id, label, glyph, on, cx)
        };
        item.on_click(cx.listener(move |this, _, window, cx| this.go(to, window, cx)))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        // Só entra aqui o destino que já existe neste app.
        let destinations = [
            (Place::Home, "nav-home", nav::HOME, "home.svg"),
            (Place::Library, "nav-library", nav::LIBRARY, "library.svg"),
            (Place::Piles, "nav-piles", nav::PILES, "pile.svg"),
            (Place::Search, "nav-search", nav::SEARCH, "icons/search.svg"),
            (
                Place::Settings,
                "nav-settings",
                nav::SETTINGS,
                "settings.svg",
            ),
        ]
        .map(|destination| self.destination(destination, cx));
        let closed = collapsed(cx);
        let mark = icon("brand.svg", 22., palette.accent);
        let name = div()
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(app::NAME);
        let account = div().min_w_0().child(self.account(cx));
        let bell = div().flex_none().child(self.bell.clone());
        // A conta não sai do lugar: recolhida, é o sino que vai para cima dela.
        let foot = if closed {
            div().flex_col().child(bell).child(account)
        } else {
            div().child(account.flex_1()).child(bell)
        };
        div()
            .id("sidebar")
            .on_hover(cx.listener(|this, near, _, cx| {
                this.near = *near;
                cx.notify();
            }))
            .w(sidebar_width(cx))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .map(|this| {
                if closed {
                    this.px_2().py_4()
                } else {
                    this.p_4()
                }
            })
            .border_r_1()
            .border_color(palette.line)
            .bg(palette.card)
            .child(
                div()
                    .mb_8()
                    .h_6()
                    .flex()
                    .items_center()
                    .gap_2()
                    .map(|this| {
                        if closed {
                            this.justify_center().child(mark)
                        } else {
                            this.px_2().child(mark).child(name)
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(closed, |this| this.items_center())
                    .gap_1()
                    .children(destinations),
            )
            .child(div().flex_1().min_h_0().mt_6().child(self.pins.clone()))
            .child(
                foot.pt_2()
                    .border_t_1()
                    .border_color(palette.line)
                    .flex()
                    .items_center()
                    .gap_1(),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.place == Place::Settings && self.pages.is_empty() {
            return self.settings.clone().into_any_element();
        }
        div()
            .relative()
            .size_full()
            .flex()
            .child(self.sidebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .map(|this| match self.pages.last() {
                        Some((Page::Pile(pile), _)) => this.child(pile.clone()),
                        Some((Page::Title(title), _)) => this.child(title.clone()),
                        Some((Page::Found(found), _)) => this.child(found.clone()),
                        None => match self.place {
                            Place::Home => this.child(self.home.clone()),
                            Place::Library => this.child(self.library.clone()),
                            Place::Piles => this.child(self.piles.clone()),
                            Place::Search => this.child(self.search.clone()),
                            Place::Notifications => this.child(self.notices.clone()),
                            // Só enquanto a obra que estava aberta não se fecha.
                            Place::Settings => this,
                        },
                    }),
            )
            .child(self.handle(cx))
            .into_any_element()
    }
}
