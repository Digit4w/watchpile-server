//! Trazer a biblioteca de outro lugar, buscar a arte que falta e reler os provedores.
//! Os três são trabalhos longos do servidor, e esta seção acompanha todos.
mod result;
mod sources;
mod work;

use super::{Event, Panel, Section, divided, header, signed_out, unreadable};
use crate::client::{self, Client, Failure};
use crate::copy::settings::import as copy;
use crate::widgets::field_error;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;
use watchpile_server::api::{ImportJob, ImportMode, ImportStatus};

/// De quanto em quanto tempo se pergunta como vai um trabalho.
const EVERY: Duration = Duration::from_secs(1);

/// A peça que mandou alguma coisa ao servidor. É nela que a recusa aparece.
#[derive(Clone, PartialEq)]
enum Piece {
    /// A caixa de uma fonte.
    Source(&'static str),
    /// Um trabalho que está à vista.
    Work(i64),
    Fill,
    Refresh,
    Result,
}

/// Um serviço que se lê pelo nome de quem tem a lista lá.
struct Profile {
    slug: &'static str,
    username: Entity<InputState>,
}

pub struct Import {
    client: Client,
    status: Option<ImportStatus>,
    broken: bool,
    mode: ImportMode,
    file: Option<PathBuf>,
    no_picker: bool,
    profiles: Vec<Profile>,
    /// O pedido que está no ar.
    asking: Option<Piece>,
    failed: Option<(Piece, &'static str)>,
    /// Há um trabalho que vai mudar a biblioteca, e o fim dele interessa às outras telas.
    changing: bool,
    /// Largar a tarefa para de acompanhar.
    watching: Task<()>,
    _typing: Vec<Subscription>,
}

impl EventEmitter<Event> for Import {}

impl Import {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut typing = Vec::new();
        let profiles = ["mal", "anilist"].map(|slug| {
            let username = cx.new(|cx| {
                InputState::new(window, cx).placeholder(copy::username(copy::source(slug)))
            });
            typing.push(
                cx.subscribe(&username, move |this: &mut Self, _, event, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.bring_profile(slug, cx);
                    }
                    cx.notify();
                }),
            );
            Profile { slug, username }
        });
        Self {
            client,
            status: None,
            broken: false,
            mode: ImportMode::Skip,
            file: None,
            no_picker: false,
            profiles: profiles.into(),
            asking: None,
            failed: None,
            changing: false,
            watching: Task::ready(()),
            _typing: typing,
        }
    }

    /// O import que ocupa o servidor.
    fn running(&self) -> Option<&ImportJob> {
        self.status.as_ref()?.running.as_ref()
    }

    /// Lê como estão as coisas, e continua lendo enquanto houver o que acompanhar.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.watching = cx.spawn(async move |this, cx| {
            loop {
                let client = client.clone();
                let asking = cx.background_spawn(async move { client.import_status() });
                let status = asking.await;
                let more = this.update(cx, |this, cx| {
                    cx.notify();
                    this.read(status, cx)
                });
                if !more.unwrap_or_default() {
                    return;
                }
                cx.background_executor().timer(EVERY).await;
            }
        });
    }

    /// Devolve se ainda há trabalho andando.
    fn read(&mut self, status: client::Result<ImportStatus>, cx: &mut Context<Self>) -> bool {
        let status = match status {
            Ok(status) => status,
            Err(failure) => {
                self.broken = true;
                signed_out(&failure, cx);
                return false;
            }
        };
        let runs = |job: &Option<ImportJob>| job.as_ref().is_some_and(ImportJob::is_running);
        let changing = runs(&status.running) || runs(&status.refreshing);
        let more = changing || runs(&status.enriching);
        if self.changing && !changing {
            cx.emit(Event::Imported);
        }
        self.changing = changing;
        self.status = Some(status);
        more
    }

    /// Manda alguma coisa ao servidor, e lê em seguida como ficou.
    fn ask(
        &mut self,
        piece: Piece,
        cx: &mut Context<Self>,
        request: impl FnOnce(&Client) -> client::Result<()> + Send + 'static,
    ) {
        if self.asking.is_some() {
            return;
        }
        self.asking = Some(piece.clone());
        self.failed = None;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { request(&client) });
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.asking = None;
                match answer {
                    // Um arquivo pequeno termina antes da primeira pergunta.
                    Ok(()) => {
                        this.changing |= matches!(piece, Piece::Source(_) | Piece::Refresh);
                    }
                    Err(failure) => {
                        signed_out(&failure, cx);
                        this.failed = Some((piece.clone(), why(&piece, &failure)));
                    }
                }
                this.watch(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn stop(&mut self, piece: Piece, job: i64, cx: &mut Context<Self>) {
        self.ask(piece, cx, move |client| client.stop_job(job));
    }

    /// O que deu errado nesta peça.
    fn error(&self, piece: &Piece, cx: &App) -> Option<AnyElement> {
        let (_, why) = self.failed.as_ref().filter(|(failed, _)| failed == piece)?;
        Some(field_error("import-error", *why, cx).into_any_element())
    }
}

fn why(piece: &Piece, failure: &Failure) -> &'static str {
    match (piece, failure) {
        (Piece::Source(_), Failure::Refused(409)) => copy::ALREADY_IMPORTING,
        (Piece::Source("csv"), Failure::Refused(413)) => copy::FILE_TOO_LARGE,
        (Piece::Source("csv"), Failure::Refused(400)) => copy::FILE_EMPTY,
        (Piece::Source("csv"), Failure::Broken(_)) => copy::FILE_UNREADABLE,
        (Piece::Refresh, Failure::Refused(422)) => copy::NOTHING_LINKED,
        _ => copy::FAILED,
    }
}

impl Panel for Import {
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.broken, self.no_picker, self.failed) = (false, false, None);
        self.watch(cx);
        cx.notify();
    }
}

impl Render for Import {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Import, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(status) = &self.status else {
            return page;
        };
        let work = self.work(status, cx);
        let start = self.start(status, cx);
        let start = if work.is_empty() {
            start
        } else {
            divided(start, cx).pt_6()
        };
        page.child(
            div()
                .flex()
                .flex_col()
                .gap_6()
                .children(work)
                .child(start)
                .children(self.result(status, cx))
                .child(self.fill(status, cx))
                .child(self.refresh(status, cx)),
        )
    }
}
