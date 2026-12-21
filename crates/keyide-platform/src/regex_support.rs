//! 中性正则校验辅助：产品包不得直接依赖第三方 regex crate，经此封装使用正则编译/替换。

pub use regex::{Captures, Regex};
