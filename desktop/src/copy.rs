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
