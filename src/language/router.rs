//! 语言特性路由入口（F-7/F-9）：实现已迁入 `keyide_platform::language::router`。

#[allow(unused_imports)]
pub use keyide_platform::language::router::{
    DEFAULT_LSP_FEATURE_TIMEOUT, FeatureSource, LanguageFeature, LanguageFeatureRouter,
    PSI_DIAGNOSTIC_SOURCE, RouteMeta, Routed, RoutedLocation, merge_diagnostics,
    psi_file_diagnostics, psi_view_diagnostics,
};
