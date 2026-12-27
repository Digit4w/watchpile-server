//! O que este servidor andou fazendo. A caixa acompanha o que chega enquanto está no fim,
//! e quem subiu para ler não perde o lugar.
mod line;

use super::saving::{Saving, keep};
use super::{Event, Panel, Section, described, header, row, signed_out, status, unreadable};
use crate::client::{self, Client, Slice};
use crate::copy::settings::logs as copy;
use crate::theme::{ActivePalette as _, RADIUS_LG};
use crate::widgets::{chip, field_error, patiently, pressable};
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use line::{Line, copied};
use std::time::Duration;
use watchpile_server::api::{LogFilter, LogPage, LogUsage};

/// De quanto em quanto tempo se pergunta se há linha nova.
const EVERY: Duration = Duration::from_secs(2);
/// Quanto o botão diz que copiou.
const COPIED_FOR: Duration = Duration::from_secs(2);
/// Abaixo disto a caixa não se lê, e a página rola.
const SHORTEST: Pixels = px(320.);

const FILTERS: [(&str, LogFilter); 3] = [
    ("log-all", LogFilter::All),
    ("log-warnings", LogFilter::Warn),
    ("log-errors", LogFilter::Error),
];

pub struct Logs {
    client: Client,
    filter: LogFilter,
    lines: Vec<Line>,
    /// Tem uma linha para cada uma de `lines`.
    list: ListState,
    usage: Option<LogUsage>,
    has_older: bool,
    /// Trocar de recorte larga a tarefa, e com ela a resposta.
    loading_older: Option<Task<()>>,
    older_failed: bool,
    /// Quantas chegaram desde que se saiu do fim.
    unseen: usize,
    copied: Option<Task<()>>,
    saving: Saving,
    ready: bool,
    skeleton: bool,
    broken: bool,
    /// Largar esta tarefa é parar de acompanhar.
    following: Task<()>,
}

impl Logs {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            filter: LogFilter::All,
            lines: Vec::new(),
            list: following(0),
            usage: None,
            has_older: false,
            loading_older: None,
            older_failed: false,
            unseen: 0,
            copied: None,
            saving: Saving::Idle,
            ready: false,
            skeleton: false,
            broken: false,
            following: Task::ready(()),
        }
    }

    /// Outro recorte é outra lista, lida do zero.
    fn narrow(&mut self, filter: LogFilter, cx: &mut Context<Self>) {
        if filter != self.filter {
            self.filter = filter;
            self.read(cx);
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.list = following(0);
        (self.has_older, self.loading_older, self.older_failed) = (false, None, false);
        (self.unseen, self.ready, self.broken) = (0, false, false);
        self.following = cx.spawn(async move |this, cx| {
            let Ok(asking) = this.update(cx, |this, cx| this.ask(Slice::Newest, cx)) else {
                return;
            };
            let first = |_: &Self, _: &App| true;
            let page = patiently(&this, asking, first, |this| &mut this.skeleton, cx).await;
            let ready = this.update(cx, |this, cx| {
                cx.notify();
                this.start(page, cx)
            });
            if !ready.unwrap_or_default() {
                return;
            }
            loop {
                cx.background_executor().timer(EVERY).await;
                let newer = this.update(cx, |this, cx| {
                    let last = this.lines.last().map_or(0., Line::at);
                    this.ask(Slice::After(last), cx)
                });
                let Ok(newer) = newer else {
                    return;
                };
                // Uma rodada que falha não estraga o que está na tela, e a outra tenta.
                if let Ok(page) = newer.await {
                    this.update(cx, |this, cx| this.append(page, cx)).ok();
                }
            }
        });
        cx.notify();
    }

    fn ask(&self, slice: Slice, cx: &mut Context<Self>) -> Task<client::Result<LogPage>> {
        let (client, filter) = (self.client.clone(), self.filter);
        cx.background_spawn(async move { client.logs(filter, slice) })
    }

    /// Devolve se há uma lista para acompanhar.
    fn start(&mut self, page: client::Result<LogPage>, cx: &mut Context<Self>) -> bool {
        match page {
            Ok(page) => {
                self.lines = page.lines.into_iter().map(Line::new).collect();
                self.list = following(self.lines.len());
                self.has_older = page.has_older;
                self.usage = Some(page.usage);
                self.ready = true;
            }
            Err(failure) => {
                self.broken = true;
                signed_out(&failure, cx);
            }
        }
        self.ready
    }

    fn append(&mut self, page: LogPage, cx: &mut Context<Self>) {
        self.usage = Some(page.usage);
        let (end, count) = (self.lines.len(), page.lines.len());
        self.lines.extend(page.lines.into_iter().map(Line::new));
        self.list.splice(end..end, count);
        self.unseen += count;
        cx.notify();
    }

    /// As mais antigas entram antes do que se lê, e o que se lê não sai do lugar.
    fn load_older(&mut self, cx: &mut Context<Self>) {
        let Some(first) = self.lines.first().map(Line::at) else {
            return;
        };
        self.older_failed = false;
        let asking = self.ask(Slice::Before(first), cx);
        self.loading_older = Some(cx.spawn(async move |this, cx| {
            let page = asking.await;
            this.update(cx, |this, cx| {
                this.loading_older = None;
                match page {
                    Ok(page) => {
                        this.list.splice(0..0, page.lines.len());
                        this.lines
                            .splice(0..0, page.lines.into_iter().map(Line::new));
                        this.has_older = page.has_older;
                    }
                    Err(failure) => {
                        this.older_failed = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(copied(&self.lines)));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        self.saving = Saving::Running;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.log_files() });
        cx.spawn(async move |this, cx| {
            let saving = match asking.await {
                Ok(file) => keep(file, cx).await,
                Err(failure) => {
                    this.update(cx, |_, cx| signed_out(&failure, cx)).ok();
                    Saving::Failed(copy::NOT_READ)
                }
            };
            this.update(cx, |this, cx| {
                this.saving = saving;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn file(&self, cx: &mut Context<Self>) -> Div {
        let about = described(copy::FILE, copy::FILE_BODY, cx)
            .children(
                self.usage
                    .as_ref()
                    .map(|usage| status("log-files", copy::held(usage), cx)),
            )
            .children(self.saving.told("log-saved", "log-not-saved", cx));
        let copy_label = if self.copied.is_some() {
            copy::COPIED
        } else {
            copy::COPY
        };
        let nothing = self.usage.as_ref().is_none_or(|usage| usage.files == 0);
        let actions = div()
            .flex()
            .gap_2()
            .child(
                Button::new("copy-log")
                    .outline()
                    // Dizer que copiou não mexe no botão do lado.
                    .min_w(px(80.))
                    .label(copy_label)
                    .disabled(self.lines.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
            .child(
                Button::new("save-log")
                    .outline()
                    .label(copy::SAVE)
                    .disabled(nothing || self.saving.is_running())
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            );
        row(about, actions)
            .pb_4()
            .border_b_1()
            .border_color(cx.palette().line)
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips = FILTERS.map(|(id, filter)| {
            chip(id, copy::filter(filter), self.filter == filter, true, cx)
                .h_8()
                .px_3()
                .text_size(px(14.))
                .on_click(cx.listener(move |this, _, _, cx| this.narrow(filter, cx)))
        });
        div()
            .id("log-filters")
            .role(Role::Group)
            .aria_label(copy::SHOW)
            .mt_4()
            .mb_3()
            .flex()
            .gap_2()
            .children(chips)
    }

    /// Quantas linhas há na tela, e o caminho para as de antes.
    fn bar(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let count = self.lines.len();
        let showing = (count > 0).then(|| {
            let text = copy::showing(count);
            div()
                .id("log-count")
                .role(Role::Status)
                .aria_label(text.clone())
                .child(text)
                .test_support()
        });
        let loading = self.loading_older.is_some();
        let label = if loading { copy::LOADING } else { copy::OLDER };
        let older = self.has_older.then(|| {
            pressable("load-older", label, !loading, cx)
                .hover(|style| style.text_color(palette.ink).underline())
                .child(label)
                .when(!loading, |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.load_older(cx)))
                })
        });
        div()
            .flex_none()
            .min_h_9()
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .border_b_1()
            .border_color(palette.line)
            // O canto redondo da caixa não corta o que está dentro dela.
            .rounded_t(RADIUS_LG - px(1.))
            .bg(palette.card)
            .text_size(px(12.))
            .text_color(palette.faint)
            .child(div().children(showing))
            .children(older)
    }

    fn line(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(line) = self.lines.get(index) else {
            return Empty.into_any_element();
        };
        // A hora não diz de que dia ela é.
        let day = index
            .checked_sub(1)
            .and_then(|before| self.lines.get(before))
            .is_none_or(|before| before.day != line.day)
            .then(|| {
                div()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .font_family(cx.theme().font_family.clone())
                    .text_color(palette.faint)
                    .child(copy::day(line.day))
            });
        let tone = if line.is_error() {
            palette.danger
        } else if line.is_warning() {
            palette.warning
        } else {
            palette.faint
        };
        let open = line.open;
        let label = if open {
            copy::HIDE_DETAILS
        } else {
            copy::SHOW_DETAILS
        };
        let details = line.details().map(|details| {
            let toggle = pressable(("log-details", index), label, true, cx)
                .aria_expanded(open)
                .text_color(palette.faint)
                .hover(|style| style.text_color(palette.ink).underline())
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(line) = this.lines.get_mut(index) {
                        line.open = !line.open;
                        this.list.remeasure_items(index..index + 1);
                        cx.notify();
                    }
                }));
            div().child(div().flex().child(toggle)).when(open, |this| {
                this.child(
                    div()
                        .my_1()
                        .pl_3()
                        .border_l_1()
                        .border_color(palette.line)
                        .text_color(palette.muted)
                        .child(details.to_owned()),
                )
            })
        });
        let text = div()
            .flex_1()
            .min_w_0()
            .child(line.message().to_owned())
            .when(!line.fields.is_empty(), |this| {
                this.child(div().text_color(palette.faint).child(line.fields.clone()))
            })
            .children(details);
        div()
            .w_full()
            .children(day)
            .child(
                div()
                    .id(("log-line", index))
                    .role(Role::ListItem)
                    .aria_label(line.text())
                    .px_3()
                    .flex()
                    .gap_3()
                    .hover(|style| style.bg(palette.raised))
                    .child(
                        div()
                            .w_16()
                            .flex_none()
                            .text_color(palette.faint)
                            .child(line.time.clone()),
                    )
                    .child(
                        div()
                            .w_12()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tone)
                            .child(line.level()),
                    )
                    .child(text)
                    .test_support(),
            )
            .into_any_element()
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let all = self.filter == LogFilter::All;
        let (title, body) = if all {
            (copy::EMPTY, copy::EMPTY_BODY)
        } else {
            (copy::clean(self.filter), copy::CLEAN_BODY)
        };
        div()
            .size_full()
            .px_6()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .text_center()
            .child(
                div()
                    .id("log-empty")
                    .role(Role::Status)
                    .aria_label(title)
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title)
                    .test_support(),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(cx.palette().muted)
                    .child(body),
            )
            .when(!all, |this| {
                this.child(
                    Button::new("log-show-all")
                        .outline()
                        .label(copy::SHOW_ALL)
                        .on_click(cx.listener(|this, _, _, cx| this.narrow(LogFilter::All, cx))),
                )
            })
    }

    fn viewer(&mut self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        // Quem está no fim, ou voltou a ele, já viu tudo.
        if self.list.is_following_tail() || self.list.is_scrolled_to_end() == Some(true) {
            self.unseen = 0;
        }
        let unseen = (self.unseen > 0).then(|| {
            let text = copy::unseen(self.unseen);
            let jump = pressable("log-unseen", text.clone(), true, cx)
                .rounded_full()
                .px_3()
                .py_1p5()
                .border_1()
                .border_color(palette.line)
                .bg(palette.raised)
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .child(text)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.set_follow_mode(FollowMode::Tail);
                    cx.notify();
                }));
            div()
                .absolute()
                .bottom_3()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(jump)
        });
        let content = if !self.ready {
            div().children(self.skeleton.then(|| skeleton(cx)))
        } else if self.lines.is_empty() {
            self.empty(cx)
        } else {
            div()
                .size_full()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(px(12.))
                .line_height(px(20.))
                .child(
                    list(self.list.clone(), cx.processor(Self::line))
                        .size_full()
                        .py_2(),
                )
                .vertical_scrollbar(&self.list)
        };
        div()
            .flex_grow(1.)
            .min_h(SHORTEST)
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(palette.line)
            .child(self.bar(cx))
            .when(self.older_failed, |this| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(palette.line)
                        .child(field_error("older-failed", copy::OLDER_FAILED, cx)),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().absolute().inset_0().child(content))
                    .children(unseen),
            )
    }
}

/// Uma lista parada no fim, e que o acompanha.
fn following(count: usize) -> ListState {
    let list = ListState::new(count, ListAlignment::Top, px(400.));
    list.set_follow_mode(FollowMode::Tail);
    list
}

fn skeleton(cx: &App) -> Div {
    let raised = cx.palette().raised;
    let bar = || div().h_3().rounded(px(4.)).bg(raised);
    let rows = [0.6, 0.5, 0.7, 0.35, 0.6, 0.4, 0.7, 0.35].map(|width| {
        div()
            .px_3()
            .py_1()
            .flex()
            .gap_3()
            .child(bar().w_16().flex_none())
            .child(bar().w_12().flex_none())
            .child(div().flex_1().child(bar().w(relative(width))))
    });
    div().py_2().children(rows)
}

impl EventEmitter<Event> for Logs {}

impl Panel for Logs {
    fn load(&mut self, cx: &mut Context<Self>) {
        if !self.ready {
            self.read(cx);
        }
    }
}

impl Render for Logs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page =
            div()
                .flex_grow(1.)
                .flex()
                .flex_col()
                .child(header(Section::Logs, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        page.child(self.file(cx))
            .child(self.filters(cx))
            .child(self.viewer(cx))
    }
}
