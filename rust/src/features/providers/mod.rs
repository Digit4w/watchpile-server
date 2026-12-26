//! De onde vêm os metadados. Um provedor é uma linha do banco, e um cliente só lê
//! todas: nada aqui sabe o nome de nenhum deles. As regras e os porquês estão em
//! `src/features/providers/` do servidor Node.
//!
//! O resto do servidor só chama `search`, `detail`, `units` e `routes`. É por
//! trás delas que um segundo tipo de provedor entraria (brief 3.10).

pub mod cache;
pub mod credentials;
pub mod definition;
pub mod detail;
pub mod fields;
pub mod limiter;
pub mod outbound;
mod request;
pub mod routes;
pub mod search;
mod text;
pub mod units;
