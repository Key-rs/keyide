//! LSP 适配器：protocol（framing）、convert（lsp_types ↔ 中性类型）、client（状态机）、server（进程）。

mod capabilities;
mod client;
mod convert;
mod documents;
mod incoming;
pub mod protocol;
mod server;
mod service;

#[cfg(test)]
mod client_tests;

pub use client::LspClient;
pub use convert::{file_uri_to_path, path_to_file_uri};
pub use protocol::{ProtocolError, encode_message, read_message, write_message};
pub use server::LspServer;
pub use service::LspLanguageService;
