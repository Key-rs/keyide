//! 应用侧的图标资源。
//!
//! `gpui_kit::assets::Assets` 只内嵌组件自带的那一百多枚 Lucide，工具窗口竖条要用的
//! 图标不在名单里；缺了的数据不会报错，`svg().path()` 直接画不出东西，按钮就只剩一个空位。
//! 所以这里把本程序用到的图标显式声明一份，再与组件包合并。

use std::borrow::Cow;

use gpui_kit::AssetSource;

// 组件默认包（`default-icons.txt` 那 107 枚）里没有的都要在这里点名，否则运行时只画出一个空位。
gpui_kit::assets::icon_assets!(
    AppIcons,
    [
        FolderTree,
        ListTree,
        Boxes,
        Hammer,
        SquareTerminal,
        GitCommitHorizontal,
        GitPullRequest,
        CircleAlert,
        Bell
    ]
);

/// 喂给 `application().with_assets`：本程序的图标优先，其余落到组件自带包。
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = AppIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<gpui_kit::SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(AppIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::panels::PanelKind;

    #[test]
    fn every_rail_icon_ships_in_the_binary() {
        for kind in PanelKind::ALL {
            let Some(icon) = kind.icon() else { continue };
            let found = AppAssets.load(&icon.path()).expect("读取内嵌图标失败");
            let Some(bytes) = found else {
                panic!("{kind:?} 的图标 {icon:?} 没被打进二进制，竖条上会是一个空位");
            };
            assert!(bytes.starts_with(b"<svg"), "{icon:?} 的内容不是一枚 SVG");
        }
    }
}
