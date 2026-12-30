//! Os textos da tela. Nenhum componente escreve o seu: é o que deixa a tradução
//! entrar depois, como nos `*.copy.ts` do client web.

pub mod app {
    pub const NAME: &str = "Watchpile";
    pub const FAILED: &str = "Watchpile couldn't start.";
    pub const QUIT: &str = "Quit Watchpile";
    pub const EDIT: &str = "Edit";
    pub const UNDO: &str = "Undo";
    pub const REDO: &str = "Redo";
    pub const CUT: &str = "Cut";
    pub const COPY: &str = "Copy";
    pub const PASTE: &str = "Paste";
    pub const SELECT_ALL: &str = "Select All";
}

pub mod nav {
    pub const HOME: &str = "Home";
    pub const LIBRARY: &str = "Library";
    pub const PILES: &str = "Piles";
    pub const SEARCH: &str = "Search";
    pub const SETTINGS: &str = "Settings";
    pub const PINNED: &str = "PINNED";
    pub const COLLAPSE: &str = "Collapse sidebar";
    pub const EXPAND: &str = "Expand sidebar";
}

pub mod account {
    pub const MENU: &str = "Account menu";
    pub const ADMIN: &str = "Admin";
    pub const MEMBER: &str = "Member";
    pub const LOG_OUT: &str = "Log out";
}

pub mod login {
    pub struct Copy {
        pub title: &'static str,
        pub subtitle: &'static str,
        pub submit: &'static str,
    }

    pub const LOG_IN: Copy = Copy {
        title: "Welcome back",
        subtitle: "Log in to your Watchpile.",
        submit: "Log in",
    };
    pub const SET_UP: Copy = Copy {
        title: "Set up Watchpile",
        subtitle: "You're the first person here — create the admin account to get started.",
        submit: "Create admin account",
    };
    pub const USERNAME: &str = "Username";
    pub const PASSWORD: &str = "Password";
    pub const PASSWORD_HINT: &str = "At least 8 characters.";
    pub const INVALID: &str = "Incorrect username or password.";
    pub const BROKEN: &str = "Couldn't reach the server. Try again.";
}

pub mod home {
    use crate::widgets::Question;
    use watchpile_server::api::Kind;

    pub const EMPTY: &str = "Your home is empty";
    pub const EMPTY_BODY: &str =
        "Add a widget to keep the titles you're following in front of you.";
    pub const BROKEN: &str = "Your widgets couldn't be read. Try again — if it keeps happening, the log has the details.";
    pub const WHOLE_LIBRARY: &str = "Whole library";
    pub const NOTHING: &str = "Nothing matches this widget yet.";
    pub const NOT_BUILT: &str = "This kind of widget doesn't show anything yet.";

    pub const EDIT: &str = "Edit layout";
    pub const DONE: &str = "Done";
    pub const ADD: &str = "Add widget";
    pub const ADD_HINT: &str = "Drag one onto your home, or click to add it at the end.";
    pub const ADD_SOURCE: &str =
        "A widget with no pile shows your whole library. Pick a source after adding it.";
    pub const ADD_FAILED: &str = "Couldn't add the widget. Try again.";
    pub const CLOSE: &str = "Close";

    pub const DRAG: &str = "Drag to reorder";
    pub const REORDERED: &str = "Done reordering";
    pub const RESIZE: &str = "Drag to resize";
    pub const UNARRANGED: &str = "Couldn't save the layout. Your widgets are back where they were.";
    pub const CONFIGURE: &str = "Widget settings";
    pub const NAME: &str = "Name";
    pub const NAME_PLACEHOLDER: &str = "Optional";
    pub const TYPE: &str = "Widget type";
    pub const SOURCE: &str = "Source";
    pub const SOURCE_HINT: &str = "No pile selected. Shows everything, filters still apply.";
    pub const LIMIT: &str = "Show at most";
    pub const NO_LIMIT: &str = "No limit";
    pub const UNSAVED: &str = "Couldn't save. Nothing was changed — try again.";

    pub const REMOVE: &str = "Remove widget";
    pub const REMOVING: Question = Question {
        title: "Remove this widget?",
        body: "The pile and its titles stay. Only the widget goes away.",
        confirm: "Remove",
    };
    pub const NOT_REMOVED: &str = "Couldn't remove it. Try again.";

    pub const fn describe(kind: Kind) -> &'static str {
        match kind {
            Kind::List => "One line each, with progress",
            Kind::Grid => "Covers, several per row",
            Kind::Scroll => "A single row that slides",
            Kind::Stats => "Numbers about your library",
        }
    }

    pub const fn kind(kind: Kind) -> &'static str {
        match kind {
            Kind::List => "List",
            Kind::Grid => "Grid",
            Kind::Scroll => "Scroll",
            Kind::Stats => "Stats",
        }
    }
}

/// O primeiro uso, depois da conta.
pub mod setup {
    /// As línguas em que o produto se publica. A primeira é a que vale sem escolha.
    pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("pt-BR", "Português")];

    pub const TITLE: &str = "Set up this server";
    pub const BODY: &str = "This happens once. Everything here can change later.";
    pub const LANGUAGE: &str = "Server language";
    pub const LANGUAGE_HINT: &str =
        "Falls back to this when something has no name in the language you read.";
    pub const TYPES: &str = "Media types";
    pub const TYPES_HINT: &str = "Turn off what you don't track. You can add them back later.";
    pub const NO_UNIT: &str = "No unit";
    pub const SUBMIT: &str = "Finish setup";
    pub const SAVING: &str = "Saving…";
    pub const NEEDS_ONE: &str = "Pick at least one media type";
    pub const FAILED: &str = "Couldn't save. Nothing was changed — try again.";
    pub const UNREADABLE: &str = "Couldn't load the media types";
    pub const UNREADABLE_BODY: &str =
        "The server didn't answer. Nothing has been set up yet, so it's safe to try again.";

    pub fn track(name: &str) -> String {
        format!("Track {name}")
    }
}

pub mod error {
    pub const TITLE: &str = "Something went wrong";
    pub const BODY: &str = "Your library couldn't be read. Try again — if it keeps happening, the log has the details.";
    pub const RETRY: &str = "Try again";
}

pub mod entry {
    use crate::widgets::Question;
    use watchpile_server::api::Status;

    pub const DECREASE: &str = "Decrease progress";
    pub const INCREASE: &str = "Increase progress";

    pub const EDIT_TRACKING: &str = "Edit tracking";
    pub const PROGRESS: &str = "Progress";
    pub const OF: &str = "of";
    pub const SAVE: &str = "Save";

    pub const DRAG: &str = "Drag to reorder";
    pub const MORE_ACTIONS: &str = "More actions";
    pub const OPEN: &str = "View details";
    pub const EDIT: &str = "Edit title";
    pub const ADD_TO_PILE: &str = "Add to pile";
    pub const REFRESH: &str = "Refresh data";
    pub const REFRESHING: &str = "Refreshing…";
    pub const REFRESH_UNAVAILABLE: &str = "No provider linked to refresh from";
    pub const REORDER: &str = "Reorder in this widget";
    pub const REORDER_PILE: &str = "Reorder in this pile";
    pub const LEAVE: &str = "Remove from pile";
    pub const REMOVE: &str = "Remove from library";
    pub const REMOVING: Question = Question {
        title: "Remove this work?",
        body: "It leaves every pile, and its progress history goes with it. This one cannot be undone.",
        confirm: "Remove",
    };
    pub const CANCEL: &str = "Cancel";

    pub fn rating(value: f64) -> String {
        format!("Rating {value:.1}")
    }

    pub const fn status(status: Status) -> &'static str {
        match status {
            Status::Watching => "Watching",
            Status::Completed => "Completed",
            Status::Dropped => "Dropped",
            Status::Planned => "Planned",
            Status::OnHold => "On hold",
        }
    }
}

/// A folha de acrescentar e de editar uma obra.
pub mod form {
    pub struct Copy {
        pub title: &'static str,
        pub body: &'static str,
        pub submit: &'static str,
        pub failed: &'static str,
    }

    pub const ADD: Copy = Copy {
        title: "Add a title",
        body: "It goes into your library, and into any piles you pick.",
        submit: "Add to library",
        failed: "Couldn't add it. Try again.",
    };
    pub const EDIT: Copy = Copy {
        title: "Edit this title",
        body: "Fix what you typed in. Status, score and piles stay where they are.",
        submit: "Save changes",
        failed: "Could not save the changes. Try again.",
    };
    pub const TITLE: &str = "Title";
    pub const TITLE_PLACEHOLDER: &str = "Frieren: Beyond Journey's End";
    pub const TYPE_FROM_PROVIDER: &str = "Set by where it came from.";
    pub const TITLE_HINT: &str = "Rename it if you track it under another name.";
    pub const YEAR_UNKNOWN: &str = "Year unknown";
    pub const TOTAL_HINT: &str = "Leave it empty if it is still running.";

    pub fn total(unit: Option<&str>) -> String {
        unit.map_or("Total".to_owned(), |unit| format!("Total {unit}"))
    }

    pub fn type_locked(provider: &str) -> String {
        format!("The type came from {provider} and cannot change while the link exists.")
    }
}

/// A tela de uma obra.
pub mod title {
    use watchpile_server::api::Reason;

    pub const BACK: &str = "Back";
    pub const NO_SYNOPSIS: &str = "No description from the provider.";
    pub const TIME_SPENT: &str = "Time spent";
    pub const HOURS: &str = "Hours spent";
    pub const MINUTES: &str = "Minutes spent";
    pub const HOUR_UNIT: &str = "h";
    pub const MINUTE_UNIT: &str = "m";
    pub const DETAILS: &str = "Details";
    pub const FORMAT: &str = "Format";
    pub const YEAR: &str = "Year";
    pub const LINKS: &str = "Links";
    pub const ACTIVITY: &str = "Activity";
    pub const STARTED: &str = "Started";
    pub const LAST_ACTIVITY: &str = "Last activity";
    pub const NOTES: &str = "Notes";
    pub const ADD_NOTE: &str = "Add a note…";
    pub const NOTES_PLACEHOLDER: &str = "Anything you want to remember about it.";
    pub const SAVING: &str = "Saving…";
    pub const SAVED: &str = "Saved";
    pub const NOT_SAVED: &str = "Couldn't save";
    pub const YOUR_SCORE: &str = "Your score";
    pub const SCORE_EMPTY: &str = "—";
    pub const SCORE_HINT: &str = "Click to change";
    pub const OUT_OF_TEN: &str = "/10";
    pub const CLEAR_SCORE: &str = "Clear your score";
    pub const GONE: &str = "This title isn't here";
    pub const GONE_BODY: &str =
        "It may have been deleted from another tab. The rest of your library is still here.";
    pub const TO_LIBRARY: &str = "Back to library";
    /// O nome de um grupo de obras ligadas que o provedor não nomeou.
    pub const RELATED: &str = "Related";
    pub const MORE_LIKE_THIS: &str = "More like this";

    /// A obra do provedor, que ainda não é da pessoa.
    pub mod found {
        use watchpile_server::api::Reason;

        pub const ADD: &str = "Add to library";
        pub const ADD_HINT: &str = "It goes into your library, and into any piles you pick.";
        pub const OWNED: &str = "View in your library";
        pub const OWNED_HINT: &str =
            "Progress, status and piles live there — this page is the source’s.";
        pub const OWNED_SCORE_HINT: &str = "Set it in your library.";
        pub const NOT_THERE: (&str, &str) = (
            "The provider doesn't have this title",
            "The link may be old, or the title may have been removed from the provider's catalogue.",
        );
        pub const BROKEN: (&str, &str) = (
            "This page couldn't load",
            "Try again — if it keeps happening, the log has the details.",
        );

        pub fn unavailable(reason: Reason) -> (&'static str, &'static str) {
            match reason {
                Reason::NotConfigured => (
                    "This provider needs a key",
                    "An admin has to connect it before this page can show anything.",
                ),
                Reason::RateLimited => (
                    "Too many requests just now",
                    "The provider is limiting us. It usually clears in a minute.",
                ),
                Reason::ProviderError => (
                    "The provider answered with an error",
                    "Nothing is wrong on this server. Try again in a moment.",
                ),
                Reason::Unreachable => (
                    "Couldn't reach the provider",
                    "Check this server’s connection, then try again.",
                ),
                Reason::NotFound => NOT_THERE,
            }
        }
    }

    pub mod units {
        pub const FAILED: &str = "Couldn't load the list.";

        pub fn number(number: i64) -> String {
            format!("#{number}")
        }

        pub fn runtime(minutes: i64) -> String {
            format!("{minutes}m")
        }

        pub fn mark(number: i64) -> String {
            format!("Mark #{number} watched")
        }

        pub fn watched(done: i64, total: i64) -> String {
            format!("{done} / {total} watched")
        }
    }

    /// De quais provedores a obra fala.
    pub mod sources {
        use watchpile_server::api::Obstacle;

        pub const LABEL: &str = "Sources";
        pub const EFFECTIVE: &str = "Source";
        pub const EMPTY: &str = "Not linked to any provider.";
        pub const LINK: &str = "Link";
        pub const MAKE: &str = "Make source";
        pub const ALREADY: &str = "Details and art come from here.";
        pub const UNLINK: &str = "Unlink";
        pub const UNLINKING: &str = "Unlinking…";
        pub const UNLINK_BODY: &str = "Only the link goes. Everything you tracked stays.";
        pub const CANCEL: &str = "Cancel";

        pub const PREVIEWING: &str = "Previewing";
        pub const PREVIEW_KEEPS: &str = "Nothing you tracked changes.";
        pub const PREVIEW_LOADING: &str = "Loading…";
        pub const PREVIEW_FAILED: &str = "Couldn't load it. You can still switch.";
        pub const USE: &str = "Use this source";
        pub const USE_FAILED: &str = "Couldn't switch. Try again.";

        pub const LINK_TITLE: &str = "Link to a provider";
        pub const SEARCH: &str = "Search the provider";
        pub const SEARCHING: &str = "Searching…";
        pub const TAKEN: &str = "Another title in your library uses it";
        pub const LINK_FAILED: &str = "Couldn't link it. Try again.";
        pub const ALL_LINKED: &str = "Every source for this type is already linked.";
        pub const NO_SOURCE: &str = "No provider serves this type yet.";
        pub const NO_SOURCE_BODY: &str = "An admin has to connect one before titles can be linked.";
        pub const BROKEN: (&str, &str) = (
            "The search didn't work",
            "Try again — if it keeps happening, the log has the details.",
        );

        pub fn unlink(provider: &str) -> String {
            format!("Unlink from {provider}?")
        }

        pub fn previewing(provider: &str) -> String {
            format!("{PREVIEWING} {provider}")
        }

        pub fn link_body(title: &str) -> String {
            format!("Pick the match for “{title}”. Its details and art will come from there.")
        }

        pub fn no_results(term: &str) -> String {
            format!("Nothing found for “{term}”.")
        }

        pub const fn refusal(reason: Obstacle) -> &'static str {
            match reason {
                Obstacle::NoProvider => NO_SOURCE,
                Obstacle::NotConfigured => "This source needs a key",
                Obstacle::RateLimited => "Too many searches at once",
                Obstacle::ProviderRefused => "The source refused the search",
                Obstacle::ProviderDown => "The source is having trouble",
                Obstacle::Unreachable => "The source could not be reached",
            }
        }
    }

    pub fn from(provider: &str) -> String {
        format!("From {provider}")
    }

    pub fn progress(unit: Option<&str>) -> String {
        format!("Progress · {}", unit.unwrap_or("units"))
    }

    pub fn provider_score(provider: &str) -> String {
        format!("{provider} score")
    }

    pub fn votes(votes: i64) -> String {
        format!("{} votes", super::number(votes))
    }

    pub fn snapshot(when: &str, reason: Reason) -> String {
        let why = match reason {
            Reason::NotConfigured => "this provider needs a key",
            Reason::RateLimited => "the provider is limiting us",
            Reason::ProviderError | Reason::NotFound => "the provider answered with an error",
            Reason::Unreachable => "couldn't reach the provider",
        };
        format!("Saved copy from {when} · {why}")
    }
}

/// "12,345".
pub fn number(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::from(if value < 0 { "-" } else { "" });
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Há quanto tempo foi este instante.
pub fn since(iso: &str) -> String {
    let seconds = chrono::DateTime::parse_from_rfc3339(iso)
        .map(|then| (chrono::Utc::now() - then.to_utc()).num_seconds())
        .unwrap_or_default();
    ago(seconds)
}

/// "2 hours ago", com a palavra que se diz quando há uma: "yesterday".
fn ago(seconds: i64) -> String {
    const UNITS: [(&str, i64, Option<&str>); 6] = [
        ("year", 365 * 86_400, Some("last year")),
        ("month", 30 * 86_400, Some("last month")),
        ("week", 7 * 86_400, Some("last week")),
        ("day", 86_400, Some("yesterday")),
        ("hour", 3_600, None),
        ("minute", 60, None),
    ];
    let Some((unit, length, word)) = UNITS.into_iter().find(|(_, length, _)| seconds >= *length)
    else {
        return "now".to_owned();
    };
    match (seconds / length, word) {
        (1, Some(word)) => word.to_owned(),
        (1, None) => format!("1 {unit} ago"),
        (count, _) => format!("{count} {unit}s ago"),
    }
}

/// As pilhas de uma obra.
pub mod piles {
    pub const LABEL: &str = "Piles";
    pub const OPEN: &str = "Add to a pile";
    pub const SAVED_IN: &str = "Saved in";
    pub const SAVED_NOWHERE: &str = "Not in any pile yet.";
    pub const NONE: &str = "You don't have a pile yet.";
    pub const NONE_YET: &str = "No piles yet. Type a name to create one.";
    pub const FIND: &str = "Find a pile";
    pub const FIND_OR_CREATE: &str = "Find or create a pile";
    pub const NO_MATCH: &str = "No pile by that name.";
    pub const NEW: &str = "New pile";
    pub const NEW_NAME: &str = "Name it";
    pub const CREATE: &str = "Create";
    pub const CREATE_FAILED: &str = "Couldn't create the pile. Try again.";

    pub fn create(name: &str) -> String {
        format!("Create “{name}”")
    }

    pub fn remove(name: &str) -> String {
        format!("Remove {name}")
    }
}

/// A tela das pilhas.
pub mod pile_list {
    use super::library;
    use crate::widgets::Question;
    use watchpile_server::api::PileSort;

    pub const SEARCH: &str = "Search piles";
    pub const COLUMN_NAME: &str = "NAME";
    pub const COLUMN_DESCRIPTION: &str = "DESCRIPTION";
    pub const COLUMN_TITLES: &str = "TITLES";
    pub const COLUMN_UPDATED: &str = "UPDATED";

    pub const NAME: &str = "Name";
    pub const NAME_PLACEHOLDER: &str = "Currently watching";
    pub const NAME_HINT: &str = "Cover and description come later, from the pile itself.";
    pub const CREATE: &str = "Create pile";

    pub const ACTIONS: &str = "Pile actions";
    pub const EDIT: &str = "Edit pile";
    pub const DELETE: &str = "Delete pile";
    pub const DELETING: Question = Question {
        title: "Delete this pile?",
        body: "The pile goes away. The titles in it stay in your library.",
        confirm: "Delete",
    };

    pub const EMPTY: &str = "You don't have a pile yet";
    pub const EMPTY_BODY: &str = "A pile is a group you make by hand — a queue, a rewatch, the list you keep for someone else. Your titles do not need one to exist.";
    pub const NO_MATCH: &str = "No pile matches";
    pub const NO_MATCH_BODY: &str =
        "No pile by that name. Titles live in your library, and the search there finds them.";
    pub const CLEAR: &str = "Clear search";

    pub const EDIT_BODY: &str = "Only you see this pile.";
    pub const DESCRIPTION: &str = "Description";
    pub const DESCRIPTION_PLACEHOLDER: &str = "What is this pile for?";
    pub const BEHAVIOR: &str = "Behavior";
    pub const REMOVE_COMPLETED: &str = "Remove when completed";
    pub const REMOVE_COMPLETED_BODY: &str =
        "Titles leave this pile when you mark them completed. They stay in your library.";

    pub const COVER: &str = "Cover";
    pub const COVER_HINT: &str =
        "Square works best. Without a cover, the pile shows the first titles in it.";
    pub const COVER_ADD: &str = "Add cover";
    pub const COVER_CHANGE: &str = "Change cover";
    pub const COVER_REMOVE: &str = "Remove";
    pub const COVER_USE: &str = "Use this";
    pub const COVER_DRAG: &str = "Drag to choose what fits in the square";
    pub const COVER_TOO_LARGE: &str = "That image is too large. Pick one under 2 MB.";
    pub const COVER_UNREADABLE: &str = "That file could not be read as an image.";
    pub const COVER_UNSAVED: &str = "Could not save the cover. Try again.";
    pub const COVER_NO_PICKER: &str = "Could not open the file picker.";

    pub fn count(total: usize) -> String {
        format!("{total} {}", if total == 1 { "pile" } else { "piles" })
    }

    pub fn count_filtered(showing: usize, total: usize) -> String {
        format!("{showing} of {}", count(total))
    }

    pub fn titles(count: i64) -> String {
        library::count(count.try_into().unwrap_or_default())
    }

    pub const fn sort(sort: PileSort) -> &'static str {
        match sort {
            PileSort::Updated => "Recently updated",
            PileSort::Added => "Recently added",
            PileSort::Name => "Name A–Z",
            PileSort::Size => "Most titles",
        }
    }
}

/// A tela de uma pilha.
pub mod pile {
    use crate::piles::page::EntrySort;

    pub const SEARCH: &str = "Search in this pile";
    pub const EDIT: &str = "Edit";
    pub const NO_TITLES: &str = "No titles";
    pub const REMOVES_COMPLETED: &str = "Removes completed";
    pub const ADD: &str = "Add titles";
    pub const PINNED: &str = "Pinned";
    pub const PIN: &str = "Pin to sidebar";
    pub const UNPIN: &str = "Unpin";
    pub const MORE: &str = "More";
    pub const LESS: &str = "Less";

    pub const EMPTY: &str = "This pile is empty";
    pub const EMPTY_BODY: &str = "Add titles from your library.";
    pub const NO_MATCH: &str = "Nothing in this pile matches";
    pub const NO_MATCH_BODY: &str = "It may still be in your library.";
    pub const CLEAR: &str = "Clear search";
    pub const GONE: &str = "This pile doesn't exist";
    pub const GONE_BODY: &str = "It may have been deleted. Your other piles are still here.";
    pub const TO_PILES: &str = "Back to piles";

    pub fn updated(when: &str) -> String {
        format!("Updated {when}")
    }

    pub fn clear_type(plural: &str) -> String {
        format!("{plural}: clear filter")
    }

    pub const fn sort(sort: EntrySort) -> &'static str {
        match sort {
            EntrySort::Manual => "Manual",
            EntrySort::Title => "Title",
            EntrySort::Added => "Recently added",
            EntrySort::Rating => "Rating",
        }
    }
}

/// A folha que põe obras numa pilha.
pub mod add_titles {
    pub use super::pile::ADD as TITLE;

    pub const HINT: &str = "Not in your library yet? Add it from Library first.";
    pub const SEARCH: &str = "Search your library";
    pub const EMPTY: &str = "No title in your library matches.";
    pub const ADDED: &str = "Added";
    pub const DONE: &str = "Done";
    pub const FAILED: &str = "The title couldn't be added. Try again.";

    pub fn add(title: &str) -> String {
        format!("Add: {title}")
    }

    pub fn added(title: &str) -> String {
        format!("{ADDED}: {title}")
    }
}

pub mod library {
    use crate::prefs::ViewMode;
    use watchpile_server::api::Sort;

    pub const SEARCH: &str = "Search in Library";
    pub const ALL: &str = "All";
    pub const ANY_STATUS: &str = "Any status";
    pub const ANY_TYPE: &str = "Any type";
    pub const CLEAR_STATUS: &str = "Clear status filter";
    pub const MENU: &str = "Sort and view";
    pub const BACK: &str = "Back";
    pub const STATUS: &str = "Status";
    pub const MEDIA_TYPE: &str = "Media type";
    pub const SORT_BY: &str = "Sort by";
    pub const VIEW_AS: &str = "View as";

    pub const COLUMN_TITLE: &str = "TITLE";
    pub const COLUMN_STATUS: &str = "STATUS";
    pub const COLUMN_ADDED: &str = "ADDED";
    pub const COLUMN_RATING: &str = "RATING";
    pub const COLUMN_PROGRESS: &str = "PROGRESS";

    pub const ADD: &str = "Add title";

    pub const EMPTY: &str = "Your library is empty";
    pub const EMPTY_BODY: &str = "Everything you track lives here. Add the first one.";
    pub const NO_MATCH: &str = "No titles match";
    pub const NO_MATCH_BODY: &str =
        "Nothing in your library fits this filter. Try another type or status.";
    pub const CLEAR: &str = "Clear filters";

    pub fn count(total: usize) -> String {
        format!("{total} {}", if total == 1 { "title" } else { "titles" })
    }

    pub fn count_filtered(showing: usize, total: usize) -> String {
        format!("{showing} of {}", count(total))
    }

    pub const fn view(view: ViewMode) -> &'static str {
        match view {
            ViewMode::CompactList => "Compact list",
            ViewMode::List => "List",
            ViewMode::CompactGrid => "Compact grid",
            ViewMode::Grid => "Grid",
        }
    }

    pub const fn sort(sort: Sort) -> &'static str {
        match sort {
            Sort::Updated => "Recently updated",
            Sort::Added => "Recently added",
            Sort::Title => "Title A–Z",
            Sort::Rating => "Rating",
        }
    }
}

/// A busca no catálogo dos provedores.
pub mod search {
    pub use super::title::sources::{BROKEN, refusal};

    pub const SCOPE: &str = "Media type to search";
    pub const SOURCE: &str = "Source";
    pub const NO_SOURCE: &str = "No source";
    pub const OWNED: &str = "In your library";

    pub const IDLE: &str = "Nothing searched yet";
    pub const IDLE_LIBRARY: &str = "Looking for something you already track? Go to your library";
    pub const NO_SOURCE_BODY: &str =
        "Nothing is connected to search this type, so titles are added by typing them in.";
    pub const ADD_BY_HAND: &str = "Add manually";
    pub const ADD_IT_BY_HAND: &str = "Add it manually";
    pub const SEARCH_LIBRARY: &str = "Search your library instead";

    pub fn prompt(plural: &str, source: Option<&str>) -> String {
        match source {
            Some(source) => format!("Search {plural} on {source}"),
            None => no_source_for(plural),
        }
    }

    pub fn change_source(current: &str) -> String {
        format!("Change source: {current}")
    }

    pub fn change_source_of(plural: &str) -> String {
        format!("Change source for {plural}")
    }

    pub fn count(results: usize) -> String {
        let word = if results == 1 { "result" } else { "results" };
        format!("{results} {word}")
    }

    pub fn idle_body(plural: &str, source: &str) -> String {
        format!("Type a name above. {plural} are searched on {source}.")
    }

    pub fn no_source_for(plural: &str) -> String {
        format!("No source for {plural}")
    }

    pub fn no_results(term: &str) -> String {
        format!("No results for “{term}”")
    }

    pub fn no_results_body(source: &str, plural: &str) -> String {
        format!(
            "{source} has nothing under that name for {plural}. Check the spelling, or try another type."
        )
    }

    pub fn said_by(provider: &str) -> String {
        format!("— {provider}")
    }
}

#[cfg(test)]
mod tests {
    use super::{ago, number};

    #[test]
    fn numbers_and_times_read_like_the_web() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(-1_234_567), "-1,234,567");
        assert_eq!(ago(-5), "now");
        assert_eq!(ago(59), "now");
        assert_eq!(ago(61), "1 minute ago");
        assert_eq!(ago(3 * 3_600), "3 hours ago");
        assert_eq!(ago(86_400), "yesterday");
        assert_eq!(ago(15 * 86_400), "2 weeks ago");
        assert_eq!(ago(800 * 86_400), "2 years ago");
    }
}

pub mod notifications {
    use super::number;
    use crate::notifications::Age;
    use watchpile_server::api::{Audience, Notification};

    pub const TITLE: &str = "Notifications";
    pub const UNREAD: &str = "Unread";
    pub const DISMISS: &str = "Dismiss";
    pub const SEE_ALL: &str = "See all";
    pub const MORE: &str = "Load more";
    pub const EMPTY: (&str, &str) = (
        "You're all caught up",
        "Alerts about this server, and imports that finish, show up here.",
    );
    pub const NO_MATCH: (&str, &str) = (
        "Nothing here",
        "No notifications match this filter right now.",
    );
    pub const SHOW_ALL: &str = "Show all";
    pub const BROKEN: (&str, &str) = (
        "Can't load notifications",
        "The request failed. Try again — if it keeps happening, the log has the details.",
    );

    /// O que ainda pede alguma coisa, e não quantas há.
    pub fn unread(count: i64) -> String {
        format!("{} unread", number(count))
    }

    pub fn bell(unread: i64) -> String {
        match unread {
            0 => TITLE.to_owned(),
            count => format!("{TITLE}, {}", self::unread(count)),
        }
    }

    pub fn audience(audience: Option<Audience>) -> &'static str {
        match audience {
            None => "All",
            Some(Audience::User) => "You",
            Some(Audience::Instance) => "This instance",
        }
    }

    pub fn age(age: Age) -> &'static str {
        match age {
            Age::Today => "TODAY",
            Age::Week => "THIS WEEK",
            Age::Earlier => "EARLIER",
        }
    }

    /// O título e o corpo de um aviso. O servidor guarda o que aconteceu, e a frase é
    /// daqui.
    pub fn text(notification: &Notification) -> (String, String) {
        let word = |key| {
            notification
                .params
                .get(key)
                .and_then(|value| value.as_str())
        };
        let word = |key| word(key).unwrap_or_default();
        let count = |key| {
            notification
                .params
                .get(key)
                .and_then(|value| value.as_i64())
        };
        let count = |key| count(key).unwrap_or_default();
        match &*notification.kind {
            "update-available" => (
                format!("Watchpile {} is available", word("version")),
                "You are running an older version. Updating is up to you.".to_owned(),
            ),
            "provider-missing-key" => (
                format!("{} needs an API key", word("provider")),
                "Searching the media types it serves will not work until you add one.".to_owned(),
            ),
            "provider-embedded-key" => (
                format!("{} is using the bundled key", word("provider")),
                "Every Watchpile install shares it, so they share its rate limit too. Add your own key to be safe.".to_owned(),
            ),
            "art-cache-full" => (
                "Artwork cache is full".to_owned(),
                format!(
                    "Watchpile started dropping the least-used artwork to stay under {} MB. Raise WATCHPILE_ART_CACHE_MB to keep more.",
                    number((count("limitBytes") + (1 << 19)) >> 20)
                ),
            ),
            "import-finished" => {
                let mut body = format!("{} added to your library.", number(count("added")));
                match count("problemCount") {
                    0 => {}
                    1 => body += " 1 row couldn't be read.",
                    failed => body += &format!(" {} rows couldn't be read.", number(failed)),
                }
                let source = source(word("source"));
                (format!("Import from {source} finished"), body)
            }
            "import-failed" => (
                format!("Import from {} didn't run", source(word("source"))),
                why(word("reason")).to_owned(),
            ),
            // De um banco que uma versão mais nova já abriu.
            other => (other.to_owned(), String::new()),
        }
    }

    pub fn source(slug: &str) -> &str {
        match slug {
            "anilist" => "AniList",
            "mal" => "MyAnimeList",
            "csv" => "Watchpile",
            other => other,
        }
    }

    pub fn why(reason: &str) -> &'static str {
        match reason {
            "user-not-found" => "No profile by that name. Check the spelling and try again.",
            "private-profile" => "That profile is private, so Watchpile cannot read it.",
            "source-refused" => "The service turned the request down. Check what you entered.",
            "source-down" => "The service didn't answer. Nothing to fix here — try again later.",
            "invalid-file" => "That file isn't a Watchpile CSV. Check the columns and try again.",
            "interrupted" => "Watchpile closed while it was running. Start it again.",
            "unexpected" => "Something went wrong on our side. Start it again.",
            _ => "It stopped before finishing. Start it again.",
        }
    }
}

/// As configurações, uma seção em cada módulo.
pub mod settings {
    use super::number;
    use crate::settings::Section;

    pub const TITLE: &str = super::nav::SETTINGS;
    pub const BACK: &str = "Back to Watchpile";
    pub const YOU: &str = "YOU";
    pub const INSTANCE: &str = "THIS INSTANCE";

    pub fn section(section: Section) -> &'static str {
        match section {
            Section::Account => "Account",
            Section::Preferences => "Preferences",
            Section::Import => "Import",
            Section::Export => "Export",
            Section::MediaTypes => "Media types",
            Section::Providers => "Providers",
            Section::Network => "Network",
            Section::Storage => "Storage",
            Section::Logs => "Logs",
            Section::Updates => "Updates",
            Section::About => "About",
        }
    }

    /// O botão que leva a uma seção.
    pub fn open(destination: Section) -> String {
        format!("Open {}", section(destination).to_lowercase())
    }

    pub fn pending(section: &str, count: usize) -> String {
        let verb = if count == 1 { "needs" } else { "need" };
        format!("{section}, {count} {verb} attention")
    }

    fn counted(count: i64, one: &str, many: &str) -> String {
        format!("{} {}", number(count), if count == 1 { one } else { many })
    }

    fn titles(count: i64) -> String {
        counted(count, "title", "titles")
    }

    /// "2.4 MB". A base é 1024, que é a de `WATCHPILE_ART_CACHE_MB`.
    fn size(bytes: u64) -> String {
        let Some((unit, shift)) = [("GB", 30), ("MB", 20), ("kB", 10)]
            .into_iter()
            .find(|(_, shift)| bytes >> shift > 0)
        else {
            return counted(bytes as i64, "byte", "bytes");
        };
        let tenths = (bytes as f64 / f64::from(1 << shift) * 10.).round() as i64;
        let whole = number(tenths / 10);
        match tenths % 10 {
            0 => format!("{whole} {unit}"),
            tenth => format!("{whole}.{tenth} {unit}"),
        }
    }

    pub mod account {
        use super::titles;
        use crate::widgets::Question;

        pub const BODY: &str = "Who you are on this server.";
        pub const USERNAME: &str = "USERNAME";
        pub const ROLE: &str = "ROLE";
        pub const ADMIN_BODY: &str =
            "You set up this server: its media types and where it looks titles up.";
        pub const MEMBER_BODY: &str =
            "Your titles, piles and progress are yours. The server itself is set up by its admin.";
        pub const DANGER: &str = "Danger zone";
        pub const LIBRARY: &str = "Your library";
        pub const LIBRARY_BODY: &str = "Every title you track, with its progress, history, provider links and place in each pile. Your piles stay, empty.";
        pub const DELETE: &str = "Delete every title";
        pub const NOT_DELETED: &str = "That didn't go through. Nothing was deleted.";

        pub fn at_stake(count: usize) -> String {
            match count {
                0 => "Your library is already empty.".to_owned(),
                count => format!(
                    "Deletes {}. This cannot be undone — export your library first if you might want it back.",
                    titles(count as i64)
                ),
            }
        }

        pub fn deleting(count: usize) -> Question<String> {
            Question {
                title: "Delete every title?",
                body: format!(
                    "{} and everything tracked about them. This cannot be undone.",
                    titles(count as i64)
                ),
                confirm: "Delete",
            }
        }

        pub fn deleted(count: i64) -> String {
            format!("{} deleted.", titles(count))
        }
    }

    pub mod preferences {
        pub const BODY: &str = "What this app offers you. These choices are yours — everyone else on this server keeps their own.";
        pub const TYPES: &str = "Media types";
        pub const TYPES_BODY: &str =
            "Which types this app offers you — in filters, in search, and when you add a title.";
        pub const KEEPS: &str = "Hiding a type never touches your titles: the ones you already have stay in your library.";
        pub const NO_UNIT: &str = "No unit";
        pub const LAST: &str =
            "At least one type stays visible: it is what search and the add sheet offer.";
        pub const FAILED: &str = "That didn't save. Try again.";

        pub fn show(name: &str) -> String {
            format!("Show {name}")
        }
    }

    pub mod import {
        use super::{counted, number, titles};
        pub use crate::copy::notifications::{source, why};
        use watchpile_server::api::ImportProblem;

        pub const BODY: &str = "Bring a library in from another tracker. It runs in the background, and Watchpile notifies you when it finishes.";

        pub const ALREADY_THERE: &str = "If a title is already in your library";
        pub const SKIP: &str = "Skip";
        pub const SKIP_HINT: &str = "Nothing you already track changes.";
        pub const OVERWRITE: &str = "Overwrite";
        pub const OVERWRITE_HINT: &str =
            "Status and progress are replaced. Piles, notes, ratings and history stay.";

        pub const PUBLIC: &str = "Your profile has to be public.";
        pub const NO_KEY: &str = "This server has no key for it yet.";
        pub const START: &str = "Import";
        pub const CHOOSE: &str = "Choose file";
        pub const NO_FILE: &str = "No file chosen";
        pub const COLUMNS: &str = "The file needs a header with media_type, title and status. Other columns are optional.";
        pub const NO_PICKER: &str = "This system has no window to choose a file.";

        pub const ALREADY_IMPORTING: &str = "An import is already running on this server.";
        pub const FILE_TOO_LARGE: &str = "That file is too large. The limit is 20 MB.";
        pub const FILE_EMPTY: &str = "That file is empty.";
        pub const FILE_UNREADABLE: &str = "Couldn't read that file. Choose it again.";
        pub const FAILED: &str = "That didn't go through. Try again.";

        pub const BUSY_MINE: &str =
            "Your import is still running. You can start another when it finishes.";
        pub const BUSY_THEIRS: &str =
            "An import is running on this server. You can start yours when it finishes.";

        pub const READING: &str = "Reading your list";
        pub const ARTWORK: &str = "Fetching artwork";
        pub const DONE: &str = "Done";
        pub const NEXT: &str = "Next";
        pub const WORK_BODY: &str = "This runs in the background — you can leave this screen, as long as Watchpile stays open.";
        pub const STOPPED_BODY: &str = "Watchpile closed before this finished. Your titles are all there — only their artwork is missing.";
        pub const CONTINUE: &str = "Continue";
        pub const DISMISS: &str = "Dismiss";
        pub const STOP: &str = "Stop";
        pub const STOPPING: &str = "Stopping…";
        pub const STARTING: &str = "Starting…";

        pub const LAST: &str = "Last import";
        pub const ADDED: &str = "ADDED";
        pub const SKIPPED: &str = "ALREADY IN YOUR LIBRARY";
        pub const SKIPPED_BODY: &str = "Skipped, because that was the rule you chose.";
        pub const UPDATED: &str = "UPDATED";
        pub const UPDATED_BODY: &str =
            "Status and progress replaced, because that was the rule you chose.";
        pub const UNMATCHED: &str = "CAME IN WITHOUT A MATCH";
        pub const CLEAR: &str = "Clear history";
        pub const KEPT: &str = "Your titles stay — this only clears the record of past runs.";

        pub const FILL: &str = "Fill in missing artwork";
        pub const FILL_BODY: &str = "Fetches artwork and details for titles that don't have them yet. It skips everything already stored, so it costs only what is missing.";
        pub const FILL_NOTE: &str =
            "Also how you pick up a run that stopped halfway — it finds what is left.";

        pub const REFRESH: &str = "Refresh title data";
        pub const REFRESH_BODY: &str = "Rereads what the providers say about the titles in your library — artwork, synopsis and chapter or episode counts. Your progress, status and piles are untouched.";
        pub const REFRESH_NOTE: &str = "A title whose count grew — a manga still publishing, say — gets the new number. It never shrinks.";
        pub const REFRESH_START: &str = "Refresh library";
        pub const NOTHING_LINKED: &str = "None of your titles are linked to a provider yet.";

        /// O que uma fonte é, embaixo do nome.
        pub fn from(source: &str) -> &'static str {
            match source {
                "csv" => "A CSV exported from Watchpile",
                _ => "Anime and manga, from a public profile",
            }
        }

        pub fn username(source: &str) -> String {
            format!("Your {source} username")
        }

        pub fn bringing(source: &str) -> String {
            format!("Bringing in your {source} library")
        }

        pub fn progress(done: i64, total: i64) -> String {
            format!("{} / {}", number(done), number(total))
        }

        pub fn stopped_at(done: i64, total: i64) -> String {
            format!("Stopped at {}", progress(done, total))
        }

        pub fn failed(source: &str) -> String {
            format!("Import from {source} didn't run")
        }

        /// Por que uma obra ficou com um vínculo a menos. Quem explica é a fonte.
        pub fn unmatched(source: &str) -> &'static str {
            match source {
                "anilist" => {
                    "These are in your library. AniList sent no MyAnimeList ID for them, so they carry one source instead of two — you can link the other from each title."
                }
                "mal" => {
                    "These are in your library. MyAnimeList gave no AniList ID for them, so they carry one source instead of two — you can link the other from each title."
                }
                _ => {
                    "These are in your library. Their rows carried no source ID, so they aren't linked to a provider yet — you can link one from each title."
                }
            }
        }

        pub fn unread(count: i64) -> String {
            format!("{} couldn't be read", counted(count, "row", "rows"))
        }

        pub fn first(shown: i64, count: i64) -> String {
            format!("Showing the first {} of {}.", number(shown), number(count))
        }

        pub fn problem(problem: &ImportProblem) -> String {
            let word = |key: &str| {
                let params = problem.params.as_ref();
                params
                    .and_then(|params| params[key].as_str())
                    .unwrap_or_default()
            };
            let value = word("value");
            let body = match &*problem.kind {
                "unknown-media-type" => {
                    format!("media_type “{value}” isn't a type on this installation.")
                }
                "unknown-source" => {
                    format!("source “{value}” isn't a provider on this installation.")
                }
                "missing-identity" => "no title or no media type — nothing to record.".to_owned(),
                "invalid-status" => format!(
                    "status “{value}” isn't one of planned, watching, on-hold, completed or dropped."
                ),
                "invalid-number" => format!("{} “{value}” isn't a number.", word("field")),
                _ => "could not be read.".to_owned(),
            };
            match problem.row {
                Some(row) => format!("Row {row}: {body}"),
                None => body,
            }
        }

        pub fn fill(missing: usize) -> String {
            match missing {
                0 => "Nothing missing".to_owned(),
                missing => format!("Fill in {}", titles(missing as i64)),
            }
        }

        pub fn refreshed(updated: i64) -> String {
            match updated {
                0 => "Nothing changed — your titles were already up to date.".to_owned(),
                updated => format!("{} got a new count.", titles(updated)),
            }
        }
    }

    pub mod export {
        use super::titles;

        pub const BODY: &str =
            "Take your library with you. The file is the same CSV this server imports.";
        pub const CSV: &str = "Library as CSV";
        pub const CSV_BODY: &str = "One row per title, with status, progress and the provider link. Piles, ratings and notes are not in it yet.";
        pub const SAVE: &str = "Save…";
        pub const NOT_READ: &str = "Couldn't read your library. Try again.";

        pub fn in_library(count: usize) -> String {
            match count {
                0 => "Nothing to export yet. The file would have only its header row.".to_owned(),
                count => format!("{} in your library", titles(count as i64)),
            }
        }
    }

    pub mod saving {
        pub const NOT_WRITTEN: &str = "Couldn't write the file there. Try another folder.";
        pub const NO_PICKER: &str = "This system has no window to choose where to save.";

        pub fn saved(path: &str) -> String {
            format!("Saved to {path}")
        }
    }

    pub mod media_types {
        use super::titles;

        pub const BODY: &str =
            "The kinds of media this server can track. Everyone on this server shares them.";
        pub const ADD: &str = "Add type";
        pub const NO_UNIT: &str = "No unit";
        pub const NO_TITLES: &str = "No titles";
        pub const EMPTY: &str = "No media types yet";
        pub const EMPTY_BODY: &str =
            "Nothing can be tracked until this server has at least one type. Add the first one.";

        pub const TEMPLATES: &str = "Start from a template";
        pub const TEMPLATES_BODY: &str = "The types this product ships with. Pick one to fill the form — you can change everything before saving.";
        pub const INSTALLED: &str = "Already here";
        pub const SCRATCH: &str = "Start from scratch";
        pub const SCRATCH_BODY: &str = "A blank form, for a type this product does not ship.";

        pub const EDIT: &str = "Edit type";
        pub const NEW: &str = "New type";
        pub const FORM_BODY: &str =
            "Everyone on this server sees these changes, in their own language.";
        pub const NAME: &str = "Name";
        pub const NAME_HINT: &str = "Shown wherever a title's type appears.";
        pub const PLURAL: &str = "Plural";
        pub const PLURAL_HINT: &str = "Used in filters and counts. Not the singular with an s — that breaks in other languages.";
        pub const UNIT: &str = "Progress unit";
        pub const UNIT_PLACEHOLDER: &str = "Episodes";
        pub const UNIT_HINT: &str =
            "What one step of progress is called. Leave it empty when there is no natural unit.";
        pub const COUNTS: &str = "Count progress";
        pub const TIMES: &str = "Track time spent";
        pub const SAVE: &str = "Save";
        pub const CREATE: &str = "Create type";
        pub const FAILED: &str = "That didn't save. Try again.";
        pub const NEEDS_LANGUAGE: &str = "Fill in at least one language.";
        pub const NEEDS_ICON: &str = "Pick an icon.";

        pub const ICON: &str = "Icon";
        pub const PICK_ICON: &str = "Pick an icon";
        pub const CHANGE_ICON: &str = "Change…";
        pub const FIND_ICON: &str = "Search icons";
        pub const ICONS_HINT: &str = "Curated for legibility at badge size.";
        pub const NO_ICON: &str = "No icon by that name. Names are in English — try “book”.";

        pub const DELETE: &str = "Delete type";
        pub const UNUSED: &str = "No titles use this type, so nothing is lost.";
        pub const NOT_DELETED: &str = "That didn't go through. Nothing was deleted.";

        pub const PROVIDERS: &str = "Providers";
        pub const NO_PROVIDER: &str = "No provider serves this type, so titles are added by typing them in. Searching says so out loud instead of coming back empty.";
        pub const ADD_PROVIDER: &str = "Add a provider";
        pub const NOTHING_TO_ADD: &str =
            "No other provider serves a type yet, so there is no recipe to copy.";
        pub const LIKE_HINT: &str =
            "It will talk to this provider the same way one of these types already does.";
        pub const SOURCE: &str = "Search source";
        pub const SOURCE_HINT: &str =
            "A type can have more than one provider. This says which one answers.";
        pub const CHOSEN: &str = "Searches for this type go here.";
        pub const NO_SOURCE: &str = "No search source";
        pub const NO_SOURCE_BODY: &str = "Searches use whichever provider comes first by name.";
        pub const ONLY_SOURCE: &str =
            "The only provider for this type, so it answers every search.";

        pub fn tracked(count: i64) -> String {
            match count {
                0 => NO_TITLES.to_owned(),
                count => titles(count),
            }
        }

        pub fn missing(language: &str) -> String {
            format!("{language}, translation missing")
        }

        pub fn half_filled(language: &str) -> String {
            format!("{language} needs both a name and a plural, or neither.")
        }

        pub const fn counts(on: bool) -> &'static str {
            if on {
                "On, a title counts up — episodes, chapters, pages — and can be given a total."
            } else {
                "Off, the status is the whole story: a title is done, or it is not."
            }
        }

        pub const fn times(on: bool) -> &'static str {
            if on {
                "On, a title also records how long you spent on it — hours and minutes, with no total to reach."
            } else {
                "Off, nothing asks how long. This is separate from counting: a type can do both, one, or neither."
            }
        }

        pub fn in_use(count: i64) -> String {
            let (verb, theirs) = if count == 1 {
                ("uses", "its")
            } else {
                ("use", "their")
            };
            format!(
                "{} still {verb} this type, counting every account here. Change {theirs} type first.",
                titles(count)
            )
        }

        pub fn like(provider: &str) -> String {
            format!("Serve it like — {provider}")
        }

        pub fn stop_using(provider: &str) -> String {
            format!("Stop using {provider}")
        }

        pub fn linked(count: i64) -> String {
            let verb = if count == 1 { "points" } else { "point" };
            format!(
                "{} already {verb} at it. Unlink it there first — without this provider, artwork and details stop loading.",
                titles(count)
            )
        }
    }

    pub mod providers {
        pub const BODY: &str =
            "Where this server looks up titles. Everyone here searches through them.";
        pub const NO_TYPE: &str = "Serves no type yet";
        pub const EMPTY: &str = "No providers";
        pub const EMPTY_BODY: &str = "Without one, titles can only be added by typing them in. Watchpile ships with several — if they are gone, this install was edited by hand.";

        pub const EMBEDDED: &str = "Using the key that ships with Watchpile";
        pub const EMBEDDED_BODY: &str = "Using the key that ships with Watchpile. It is shared by every install, so it can be rate limited. Your own key is free and takes a minute.";
        pub const PASTE: &str = "Paste your key";
        pub const REMOVE: &str = "Remove";
        pub const UNDO: &str = "Undo";
        pub const WILL_REMOVE: &str = "Will be removed when you save.";
        pub const NO_CREDENTIALS: &str =
            "This provider needs no credentials — it answers public requests.";

        pub const TEST: &str = "Test connection";
        pub const ASKING: &str = "Asking…";
        pub const UNSENT: &str = "The request could not be sent.";
        pub const RESPONSE: &str = "Provider response";
        pub const ATTRIBUTION: &str = "Attribution";
        pub const SAVE: &str = "Save";
        pub const FAILED: &str = "That didn't save. Try again.";

        /// Quem configura e quem usa.
        pub fn reach(types: Option<&str>) -> String {
            match types {
                Some(types) => format!("{types} · set up by the server admin, used by everyone."),
                None => "Not used by any type yet · set up by the server admin.".to_owned(),
            }
        }

        /// Sem artigo: ele dependeria do nome que o provedor deu à chave.
        pub fn missing(labels: &[&str]) -> String {
            match labels {
                [] => String::new(),
                [only] => format!("Missing {only}"),
                [others @ .., last] => format!("Missing {} and {last}", others.join(", ")),
            }
        }

        pub fn locked_by(variable: &str) -> String {
            format!("Set by {variable}. Editing here would do nothing, so the field is locked.")
        }
    }

    pub mod network {
        pub const BODY: &str = "Choose whether other devices on your network can reach this app.";
        pub const ALLOW: &str = "Allow remote connections";
        pub const ALLOW_BODY: &str = "With this off, only this computer can reach Watchpile. Turn it on to open your library in the browser of your phone or another computer on the same network.";
        pub const RESTART: &str = "Saved. Quit and reopen Watchpile for this to take effect.";
        pub const BY_ENVIRONMENT: &str =
            "WATCHPILE_HOST decides this on this computer. Remove it to choose here.";
        pub const FAILED: &str = "Couldn't save. Nothing changed.";
        pub const ADDRESS: &str = "ADDRESS";
        pub const ADDRESS_BODY: &str =
            "Open it in the browser of the other device, and sign in with your account.";

        pub fn unknown(port: &str) -> String {
            format!("This computer's address, on port {port}")
        }
    }

    pub mod updates {
        use super::size;
        use watchpile_server::api::DownloadFailure;

        pub const BODY: &str = "Whether this app looks for a newer version, and how to get it.";
        pub const INSTALLED: &str = "INSTALLED";
        pub const CHECK_NOW: &str = "Check now";
        pub const CHECKING: &str = "Checking…";
        pub const NOT_CHECKED: &str = "Couldn't check for updates. Try again.";
        pub const BY_HAND: &str =
            "This install cannot update itself. Download the new version from its release page.";
        pub const RELEASE: &str = "Open release page";
        pub const NOTES: &str = "Release notes";
        pub const DOWNLOAD: &str = "Download";
        pub const DOWNLOADING: &str = "Downloading…";
        pub const INSTALL: &str = "Install";
        pub const INSTALLING: &str = "Installing…";
        pub const RETRY: &str = "Try again";
        pub const NOT_DOWNLOADED: &str = "Couldn't start the download. Try again.";
        pub const NOT_INSTALLED: &str = "Couldn't start the installer. Try again.";
        pub const DAILY: &str = "Check for updates";
        pub const DAILY_BODY: &str = "Once a day this app asks GitHub for the latest release. Your library and your version are never sent.";
        pub const NOT_SAVED: &str = "That didn't save. Try again.";

        pub const OFF: &str = "Update checks are off.";
        pub const NEVER: &str = "This app hasn't looked for a newer version yet.";
        pub const UNANSWERED: &str = "The last check didn't find out what the newest version is.";
        pub const NEWEST: &str = "This is the newest version published.";

        pub fn available(version: &str) -> String {
            format!("Watchpile {version} is available.")
        }

        pub fn checked(when: &str) -> String {
            format!("Last checked {when}.")
        }

        pub fn progress(received: u64, total: u64) -> String {
            format!("{} of {}", size(received), size(total))
        }

        pub fn progress_unknown(received: u64) -> String {
            format!("{} downloaded", size(received))
        }

        pub fn failed(reason: Option<DownloadFailure>) -> &'static str {
            match reason {
                Some(DownloadFailure::NoAsset) => {
                    "This release has no installer for this platform. Download it from the release page."
                }
                Some(DownloadFailure::NoRelease) => "Could not find a newer release to download.",
                Some(DownloadFailure::Failed) | None => "The download did not finish. Try again.",
            }
        }
    }

    pub mod storage {
        use super::{counted, size};
        use crate::client::Cache;

        pub const BODY: &str = "What this server keeps because it can fetch it again. Clearing either one is safe — it comes back on the next search.";
        pub const KEPT: &str = "The saved copy of each title stays: it is what keeps your library readable when a provider is down.";
        pub const CLEAR: &str = "Clear";
        pub const CLEARING: &str = "Clearing…";
        pub const FAILED: &str = "Couldn't clear that. Nothing changed.";
        const EMPTY: &str = "Nothing cached right now.";

        /// O nome de um cache e o que há nele.
        pub fn cache(cache: Cache) -> (&'static str, &'static str) {
            match cache {
                Cache::Answers => (
                    "Search results",
                    "Answers from providers, kept for six hours so the same search does not spend the quota twice.",
                ),
                Cache::Art => (
                    "Artwork",
                    "Posters and covers on disk. Clearing them frees space; they download again as you browse.",
                ),
            }
        }

        pub fn answers(count: i64, bytes: i64) -> String {
            if count == 0 {
                return EMPTY.to_owned();
            }
            let count = counted(count, "response", "responses");
            format!("{count} · {}", size(bytes as u64))
        }

        pub fn art(count: i64, bytes: i64, limit: u64) -> String {
            if count == 0 {
                return EMPTY.to_owned();
            }
            let count = counted(count, "file", "files");
            format!("{count} · {} of {}", size(bytes as u64), size(limit))
        }

        pub fn freed(bytes: i64) -> String {
            format!("{} freed.", size(bytes as u64))
        }
    }

    pub mod logs {
        use super::{counted, size};
        use chrono::NaiveDate;
        use watchpile_server::api::{LogFilter, LogUsage};

        pub const BODY: &str = "What this server has been doing: failures from providers, imports and updates. Keys and passwords are removed before anything is written, so you can share this when asking for help.";
        pub const FILE: &str = "Server log";
        pub const FILE_BODY: &str =
            "Copy takes the lines shown below. Save takes every file this server kept.";
        pub const COPY: &str = "Copy";
        pub const COPIED: &str = "Copied";
        pub const SAVE: &str = "Save…";
        pub const NOT_READ: &str = "Couldn't read the log. Try again.";
        pub const SHOW: &str = "Show";
        pub const OLDER: &str = "Load older";
        pub const LOADING: &str = "Loading…";
        pub const OLDER_FAILED: &str = "Couldn't load older lines.";
        pub const SHOW_DETAILS: &str = "Show details";
        pub const HIDE_DETAILS: &str = "Hide details";
        pub const EMPTY: &str = "Nothing logged yet";
        pub const EMPTY_BODY: &str = "Lines appear here as the server works.";
        pub const CLEAN_BODY: &str = "Nothing went wrong in the lines this server kept.";
        pub const SHOW_ALL: &str = "Show all";

        pub fn filter(filter: LogFilter) -> &'static str {
            match filter {
                LogFilter::All => "All",
                LogFilter::Warn => "Warnings",
                LogFilter::Error => "Errors",
            }
        }

        /// O vazio de quem escolheu um recorte.
        pub fn clean(filter: LogFilter) -> &'static str {
            match filter {
                LogFilter::Error => "No errors",
                _ => "No warnings or errors",
            }
        }

        pub fn held(usage: &LogUsage) -> String {
            if usage.files == 0 {
                return "No log files yet".to_owned();
            }
            let files = counted(usage.files as i64, "file", "files");
            let (taken, limit) = (size(usage.bytes), size(usage.limit_bytes));
            format!("{files} · {taken}, keeping up to {limit}")
        }

        fn lines(count: usize) -> String {
            counted(count as i64, "line", "lines")
        }

        pub fn showing(count: usize) -> String {
            format!("Showing the last {}", lines(count))
        }

        pub fn unseen(count: usize) -> String {
            format!("{} ↓", counted(count as i64, "new line", "new lines"))
        }

        pub fn day(day: NaiveDate) -> String {
            day.format("%A, %B %-d").to_string()
        }
    }

    pub mod about {
        pub const BODY: &str = "A self-hosted tracker for the things you watch, read and play.";
        pub const VERSION: &str = "VERSION";
        pub const VERSION_BODY: &str = "The version of this app and of the server inside it.";
        pub const WAITING: &str = "—";
        pub const LICENSE: &str = "LICENSE";
        pub const LICENSE_BODY: &str =
            "You run this yourself, and the source stays open to whoever you share it with.";
        pub const DATA: &str = "YOUR DATA";
        pub const DATA_BODY: &str = "Everything lives in one SQLite file on this computer. To back it up, close the app and copy that file.";
    }

    #[test]
    fn sizes_read_like_the_limit_was_written() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (1, "1 byte"),
            (1023, "1,023 bytes"),
            (1536, "1.5 kB"),
            (512 << 20, "512 MB"),
            (5 << 30, "5 GB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }
}
