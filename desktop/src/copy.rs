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
    pub const LIBRARY: &str = "Library";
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

pub mod error {
    pub const TITLE: &str = "Something went wrong";
    pub const BODY: &str = "Your library couldn't be read. Try again — if it keeps happening, the log has the details.";
    pub const RETRY: &str = "Try again";
}

pub mod entry {
    use watchpile_server::api::Status;

    pub const DECREASE: &str = "Decrease progress";
    pub const INCREASE: &str = "Increase progress";

    pub const EDIT_TRACKING: &str = "Edit tracking";
    pub const PROGRESS: &str = "Progress";
    pub const OF: &str = "of";
    pub const SAVE: &str = "Save";

    pub const MORE_ACTIONS: &str = "More actions";
    pub const EDIT: &str = "Edit title";
    pub const ADD_TO_PILE: &str = "Add to pile";
    pub const REFRESH: &str = "Refresh data";
    pub const REFRESHING: &str = "Refreshing…";
    pub const REFRESH_UNAVAILABLE: &str = "No provider linked to refresh from";
    pub const REMOVE: &str = "Remove from library";
    pub const REMOVE_TITLE: &str = "Remove this work?";
    pub const REMOVE_BODY: &str =
        "It leaves every pile, and its progress history goes with it. This one cannot be undone.";
    pub const REMOVE_CONFIRM: &str = "Remove";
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
    pub const TOTAL_HINT: &str = "Leave it empty if it is still running.";

    pub fn total(unit: Option<&str>) -> String {
        unit.map_or("Total".to_owned(), |unit| format!("Total {unit}"))
    }

    pub fn type_locked(provider: &str) -> String {
        format!("The type came from {provider} and cannot change while the link exists.")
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
