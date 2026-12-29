//! CLI 入口委托给共享 `keyide-plugin-migrate` crate。

pub fn run(args: &[String]) -> Result<(), String> {
    keyide_plugin_migrate::run(args)
}
