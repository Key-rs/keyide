//! keyide 基础契约层（Phase 5b 物理拆分）：运行时抽象、生命周期、服务容器、消息总线、
//! 版本/路径/凭据/JSON 传输与正则辅助；不依赖平台业务模块、GPUI 或产品包。

pub mod atomic_file;
pub mod bus;
pub mod credentials;
pub mod disposer;
pub mod json_transport;
pub mod paths;
pub mod regex_support;
pub mod runtime;
pub mod services;
pub mod version;
