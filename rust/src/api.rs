//! O contrato, para quem o consome em Rust. O desktop lê as mesmas structs que o
//! servidor escreve, então um campo que muda aqui não compila lá.

pub use crate::{
    features::{
        auth::Credentials,
        entries::{Entry, History, Link, Sort, Status},
        home_widgets::{Filter, Kind, Widget},
        media_types::{ICONS, LocalizedName, MediaType, Names, Template},
        meta::Meta,
        notifications::{Audience, Notification, Page as Notifications, Unread},
        piles::{Pile, PileWithDetails, Preview, Sort as PileSort},
        preferences::{SearchSources, Visibility},
        providers::{
            detail::{Reason, Relation},
            fields::encode,
            search::Found,
            units::{Group, Unit},
        },
        search::{Obstacle, ProviderName, Refusal, Results},
        setup,
        storage::{Cleared, Storage},
        titles::{Details, Units},
    },
    session::User,
};
