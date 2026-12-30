//! O contrato, para quem o consome em Rust. O desktop lê as mesmas structs que o
//! servidor escreve, então um campo que muda aqui não compila lá.

pub use crate::{
    features::{
        auth::Credentials,
        entries::{Entry, History, Link, Sort, Status},
        home_widgets::{Filter, Kind, Widget},
        import::{
            CSV_MAX_BYTES, SourceState as ImportSource, Status as ImportStatus,
            apply::Problem as ImportProblem,
            jobs::{Job as ImportJob, Mode as ImportMode},
        },
        logs::{Filter as LogFilter, Line as LogLine, Page as LogPage, Usage as LogUsage},
        media_types::{ICONS, LocalizedName, MediaType, Names, Template},
        meta::Meta,
        network::{Lock as NetworkLock, Network},
        notifications::{Audience, Notification, Page as Notifications, Unread},
        piles::{Pile, PileWithDetails, Preview, Sort as PileSort},
        preferences::{SearchSources, Visibility},
        providers::{
            credentials::{Source as CredentialSource, variable as credential_variable},
            definition::OptionSpec,
            detail::{Reason, Relation},
            fields::encode,
            routes::{CredentialState, Outcome as Probed, Public as Provider},
            search::Found,
            units::{Group, Unit},
        },
        search::{Obstacle, ProviderName, Refusal, Results},
        setup,
        storage::{Cleared, Storage},
        titles::{Details, Units},
        updates::{
            Updates,
            download::{Download, Failure as DownloadFailure, State as DownloadState},
            installer::Installer,
        },
    },
    session::User,
};
