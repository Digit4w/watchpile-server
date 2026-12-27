//! O sino da barra lateral, e a tela com tudo o que ele já avisou.
mod bell;
mod history;
mod row;

pub use bell::Bell;
pub use history::Notices;

use crate::settings::Section;

/// O que uma das duas mudou, e a outra precisa saber.
pub enum Event {
    /// Estas foram vistas.
    Read(Vec<i64>),
    Dismissed(i64),
    SeeAll,
    /// Ir resolver nas configurações.
    SetUp(Section),
    SignedOut,
}

/// A idade de um aviso, para separar os de hoje dos outros.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Age {
    Today,
    Week,
    Earlier,
}

impl Age {
    /// Data que não se lê vai para o fim, onde estraga menos.
    fn of(created_at: &str) -> Self {
        let created = chrono::DateTime::parse_from_rfc3339(created_at);
        match created.map(|then| (chrono::Utc::now() - then.to_utc()).num_days()) {
            Ok(..1) => Self::Today,
            Ok(1..7) => Self::Week,
            _ => Self::Earlier,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Age;
    use core::prelude::v1::test;

    #[test]
    fn groups_by_how_long_ago_it_was() {
        let ago = |hours| {
            let then = chrono::Utc::now() - chrono::TimeDelta::hours(hours);
            Age::of(&then.to_rfc3339())
        };
        assert_eq!(ago(23), Age::Today);
        assert_eq!(ago(25), Age::Week);
        assert_eq!(ago(24 * 7 - 1), Age::Week);
        assert_eq!(ago(24 * 7 + 1), Age::Earlier);
        assert_eq!(Age::of("ontem"), Age::Earlier);
    }
}
