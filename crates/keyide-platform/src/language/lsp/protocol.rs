//! LSP 侧公开的 framing 名称：实现移到平台共享的 [`crate::json_transport`]，这里保持原导出名。

pub use crate::json_transport::{
    TransportError as ProtocolError, encode_message, read_message, write_message,
};
