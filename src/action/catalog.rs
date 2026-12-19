//! 抄来的表（spec §4.1 / §8.1）。中文标题全部来自本机合并态实测，零自创词。
//!
//! id 前缀 `unverified:` = 界面有这行、但描述符里还没钉到 id 的条目。它**只允许出现在
//! Stub 上**（Step 4 有断言）；真 id 钉出来就整批改名、结构一行不动——四处已在 12·4 钉死
//! （出处见下表与各行的行内注释），如今全表只剩占位合成行 `unverified:整组待抄` 还带前缀。
//!
//! 取证出处：`platform/platform-impl/resources/idea/PlatformActions.xml` 的 `MainMenu`
//! 在 368 行、`FileMenu` 整棵在 369-436 行（`FileOpenGroup` 370、`FileMainSettingsGroup` 388、
//! `FilePropertiesGroup` 393、`ExportImportGroup` 412、`FileOtherSettingsGroup` 418、
//! `PrintExportGroup` 423、`FileExportGroup` 425、`PowerSaveGroup` 430、`Exit` 435）。
//! 顶层 12 组的槽位序按 spec §4.1（平台直接子项 + 5 处 `add-to-group` 锚点展开，
//! 并与本机菜单栏 43px 带的 12 个标题团块逐位吻合）。
//!
//! **带子菜单标记的行这一期一律建成 Stub 行**：spec:148 的实测串里带 `›` 的界面行共 8 条，
//! 逐条对上本表的建模 id —— `新建(N)`(`NewElementMenu`)、`最近的项目(R)`
//! (`RecentProjectListGroup`)、`文件属性`(`FilePropertiesGroup`)、`本地历史记录(U)`
//! (`LocalHistory`)、`管理 IDE 设置`(`ExportImportGroup`)、`新建项目设置`
//! (`TemplateProjectProperties`)、`将文件另存为模板(L)…`(`SaveFileAsTemplate`)、
//! `导出`(`FileExportGroup`)。
//! 这 8 行本期恒灰、点开无内容——带 `›` 的组行在平台上应是 popup 组（`NewElementMenu`/
//! `LocalHistory` 的组出处已在 12·4 钉死，见各自行内注释），唯独 `SaveFileAsTemplate` 按
//! 描述符是 action 引用不是组（实测串里它也带 `›`，两处证据不合时本表从描述符），但本表把
//! 这些行一律建成 `Member::Action` 而不是 `Member::Group`，所以 11·5 的 `tree()`
//! 不会为它们展开二级弹层，读者不要当它们是能展开的 Submenu。二级弹层随各组子项的抄表在切片 12 落。其中 `导出`(`FileExportGroup`) 已按描述符结案（切片 11·7 抉择二 A）：`PlatformActions.xml:423-429` 的 `PrintExportGroup`（非 popup 容器）里是 `<separator/>` + `FileExportGroup`（`popup="true"`，唯一子项 `ExportToHTML`）+ `Print` ⇒「导出」「打印」同组相邻两行；切片 12·3 已把 `FileExportGroup` 由 `Member::Action` 升成 `Member::Group`（子项 `ExportToHTML`，popup），与 `Print` 平级——上面"建成 `Member::Action`"那句话从此只对其余 7 条成立。

use crate::action::{ActionId, Entry, Group, Kind, Member, Place};
use keyide_platform::ui::action::{
    ActionContribution, ActionGroupContribution, ActionMember, ActionUpdateThread,
};

/// 平台 `searchable` 默认为真 ⇒ 菜单里看得见的行，命令面板也该看得见（spec §7）。
/// 只占键位的库动作不建常量——`Entry::shortcut_only` 内部就是空位集（`src/action/mod.rs`）。
pub const MENU_SEARCH: &[Place] = &[Place::MainMenu, Place::ActionSearch];

/// 平台把 `searchable="false"` 的组行排除出命令面板，本位集就只给这类行用。
/// 12·4 之后还用本位集的只剩 `ExportImportGroup`（钉到 `PlatformActions.xml:412`，
/// 组 id 与属性都在描述符里）。原先并排的 `SaveFileAsTemplate` 是按推测的 `:420`
/// `FileSettingsGroup` 空容器给的 `MENU_ONLY`——12·4 钉出真 id 后重判：描述符里它是
/// `<action>` 声明（`intellij.platform.lang.impl.actions.xml:27`），`LangActions.xml:70-72`
/// 把它挂进 `FileMenu`，该 action 无 `searchable="false"`，位集改回 `MENU_SEARCH`。
/// 本表按平台属性只裁**组自身这一行**；组内子项的可搜索性**未实测**（本机 partial clone 的
/// `ActionManagerXmlSupport.kt` 与 `ActionManagerImpl.kt` 里都找不到 `searchable` 的处理点），
/// 随各组子项的抄表逐条定。
/// `:388` 的 `FileMainSettingsGroup` 同样带 `searchable="false"`，但它是非 popup 容器，
/// 摊平后本身不出行，因此没有需要改用本位集的行。
pub const MENU_ONLY: &[Place] = &[Place::MainMenu];

pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    // (id, 界面文本, 位集)。id 一律逐字抄描述符；文本逐字抄 spec §8.1；位集逐行写死——
    // 带平台 `searchable="false"` 的只剩 `ExportImportGroup` 一行用 `MENU_ONLY`
    // （12·4 重判 `SaveFileAsTemplate` 的口径见 `MENU_ONLY` 的文档注释），其余用 `MENU_SEARCH`。
    let stubs: &[(&str, &str, &[Place])] = &[
        // —— File / FileOpenGroup（非 popup 组，摊平进文件菜单）
        // 12·4 钉：`intellij.clion.ide.core.jar::intellij.clion.ide.core.xml:48-51`——
        // `<group id="NewElementMenu" class="com.intellij.ide.actions.NewActionGroup"
        // popup="true"/>` + `<add-to-group group-id="FileOpenGroup" anchor="first"/>`；
        // 文本键 `group.NewElementMenu.text=新建(_N)`（`_N` 按本仓库惯例写作 `(N)`）。
        ("NewElementMenu", "新建(N)", MENU_SEARCH),
        ("OpenFile", "打开(O)…", MENU_SEARCH),
        ("RecentProjectListGroup", "最近的项目(R)", MENU_SEARCH),
        ("CloseProject", "关闭项目(U)", MENU_SEARCH),
        // —— File / 远程
        (
            "FileMenu.RemoteDevelopmentActions",
            "连接到远程…",
            MENU_SEARCH,
        ),
        // —— File / FileMainSettingsGroup（非 popup 组）
        ("ShowSettings", "设置(I)…", MENU_SEARCH),
        ("ShowPlugins", "插件…", MENU_SEARCH),
        // —— File / 其余行（三行的 id 都不在描述符的 `FileMenu` 直接子项里，是 CLion 侧
        // 别处 add-to-group 挂进来的；12·4 已逐行钉出真 id，出处见各自行内注释）
        // 12·4 钉：`cmake.jar::META-INF/plugin.xml:682-684` 声明，`:358-379` 经
        // `CMake.GeneralProjectActionsGroup` → `CMake.FileMenu` 挂 `FileMenu`
        // （`anchor="after" relative-to-action="FileMainSettingsGroup"`）。
        ("CMake.CreateLists", "创建 CMakeLists.txt", MENU_SEARCH),
        ("FilePropertiesGroup", "文件属性", MENU_SEARCH),
        // 12·4 钉：`CLionPlugin.xml:536-570`——组本体 `:556`（`popup="true"`），
        // `LocalHistory.MainMenuGroup` `:565-570` 经 `<add-to-group group-id="FileMenu"
        // relative-to-action="SaveAll" anchor="before"/>`（`:569`）挂入。标题沿用 spec §8.1
        // 实测串「本地历史记录(U)」；bundle 键 `group.LocalHistory.text=本地历史记录(_H)`
        // 与实测不符，取实测（裁定 R9）。INF-P1.4c 已升为 Live：保持文件菜单行位不变，
        // 点击直接打开 CLion 风格本地历史窗口（活动文件历史 / 工程最近更改）。
        ("LocalHistory", "本地历史记录(U)", MENU_SEARCH),
        ("SaveAll", "全部保存(S)", MENU_SEARCH),
        ("Synchronize", "从磁盘全部重新加载", MENU_SEARCH),
        ("InvalidateCaches", "修复 IDE 使缓存失效…", MENU_SEARCH),
        // 平台 `:412` 把这一行所在的组标了 `searchable="false"` ⇒ 只进菜单栏。
        ("ExportImportGroup", "管理 IDE 设置", MENU_ONLY),
        ("TemplateProjectProperties", "新建项目设置", MENU_SEARCH),
        // 12·4 钉：`intellij.platform.lang.impl.jar::intellij.platform.lang.impl.actions.xml:27`
        // 声明为 `<action>`，`idea/LangActions.xml:70-72` 的 `<reference ref="SaveFileAsTemplate">`
        // 挂 `FileMenu`（`anchor="after" relative-to-action="FileOtherSettingsGroup"`）。该 action
        // 无 `searchable="false"` ⇒ 位集从 `MENU_ONLY` 重判回 `MENU_SEARCH`（原 `MENU_ONLY` 是
        // 按推测的 `:420` `FileSettingsGroup` 空容器给的，重判口径见 `MENU_ONLY` 的文档注释）。
        ("SaveFileAsTemplate", "将文件另存为模板(L)…", MENU_SEARCH),
        ("FileExportGroup", "导出", MENU_SEARCH),
        // 出处：`localization-zh.jar::messages/ActionsBundle.properties` 的
        // `action.ExportToHTML.MainMenu.text=将文件或选区导出到 HTML(_H)…`（`_H` 按本仓库
        // 惯例写作 `(H)`），容器见 `idea/PlatformActions.xml:423-433`。
        ("ExportToHTML", "将文件或选区导出到 HTML(H)…", MENU_SEARCH),
        ("Print", "打印(P)…", MENU_SEARCH),
        ("TogglePowerSave", "省电模式", MENU_SEARCH),
        ("Exit", "退出(X)", MENU_SEARCH),
        // 顶层除文件组外 11 组里窗口组走现算，另 10 组（`placeholder` 共 10 次）这期只钉槽位、共用一条占位行——
        // 界面上会看见一行写着「（成员待抄）」，这是有意的：看得见、不像真菜单，
        // 且 grep `unverified:` 能把它们一次捞全。
        ("unverified:整组待抄", "（成员待抄）", MENU_SEARCH),
    ];
    let mut out: Vec<(ActionId, Entry)> = stubs
        .iter()
        .map(|(entry_id, text, places)| {
            let entry = match *entry_id {
                // P2：打开真实文件夹（原生选择器）与全部保存已接线为 Live。
                "OpenFile" => Entry::live(*text, places, || {
                    Box::new(crate::workspace_actions::OpenFolderAction)
                }),
                "SaveAll" => Entry::live(*text, places, || {
                    Box::new(crate::workspace_actions::SaveAllAction)
                }),
                "ShowSettings" => Entry::live(*text, places, || {
                    Box::new(crate::settings_actions::ShowSettingsAction)
                }),
                // INF-P1.4c：本地历史窗口（本地历史记录(U)）已接入真实服务与 UI。
                "LocalHistory" => Entry::live(*text, places, || {
                    Box::new(crate::workspace_actions::ShowLocalHistoryAction)
                }),
                _ => Entry::stub(*text, places),
            };
            (id(entry_id), entry)
        })
        .collect();
    // 今天已实现的动作不再手写：窗口组那 9 条 `Activate*ToolWindow` 自切片 11·4 起由
    // `views::entries` 按 `plugin::Registry` 现算（条目与组成员共用同一个筛选口），
    // 手写名单正是切片 10 刚清掉的那类枚举化残留，留着还会让 `register` 报 id 撞车。
    // `kit:` 前缀是本表自定的一条约定（`src/action/mod.rs` 里 `Entry::shortcut_only` 的文档行
    // 现居 `mod.rs:127-133`，指向的就是这里）：这两行是
    // gpui-kit 库自带的停靠区动作，**没有 IntelliJ 平台出处**，因此既不带平台风格的 id，
    // 也不参与 12·4 那批 `unverified:` 改名。它们只占键位、不进任何菜单——
    // `Entry::shortcut_only` 内部就是把位集写成空（`&[]`），故 `present()` 在四个位上都不放行，
    // 菜单栏与命令面板都看不见它，只有键位表（11·3）会用到。
    out.push((
        id("kit:ClosePanel"),
        Entry::shortcut_only("关闭面板", || {
            Box::new(gpui_kit::component::dock::ClosePanel)
        }),
    ));
    out.push((
        id("kit:ToggleZoom"),
        Entry::shortcut_only("最大化/还原停靠区", || {
            Box::new(gpui_kit::component::dock::ToggleZoom)
        }),
    ));
    // 命令面板入口（12·2）。文本逐字抄 `localization-zh.jar` 的
    // `action.GotoAction.text=查找操作(_F)…`（助记符按本仓库惯例写成 `(F)`）；
    // 键位出处 `$default.xml:270-272` 的 control shift A。裁定 R10：平台同样不把它放进
    // 任何位集，只占键位，故照 `kit:` 两行走 `shortcut_only`——菜单栏与面板候选都不见它，
    // 面板的候选行来自 `search::candidates`，它不在其中。
    out.push((
        id("GotoAction"),
        Entry::shortcut_only("查找操作(F)…", || {
            Box::new(crate::action::palette::GotoAction)
        }),
    ));
    // P3：转到定义（gpui-kit 编辑器动作，LSP DefinitionProvider 在焦点编辑器内消费）。
    out.push((
        id("GoToDefinition"),
        Entry::shortcut_only("转到定义", || {
            Box::new(gpui_kit::component::input::GoToDefinition)
        }),
    ));
    // P5：运行活动配置 / 停止运行（标题栏绿色按钮与键位共用）。
    out.push((
        id("RunActiveConfigAction"),
        Entry::shortcut_only("运行活动配置", || {
            Box::new(crate::run_actions::RunActiveConfigAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("StopActiveRunAction"),
        Entry::shortcut_only("停止运行", || {
            Box::new(crate::run_actions::StopActiveRunAction)
        }),
    ));
    // P5：调试与单步（标题栏调试按钮 / 编辑器断点 / Continue/Step 键位）。
    out.push((
        id("DebugActiveAction"),
        Entry::shortcut_only("调试活动配置", || {
            Box::new(crate::debug_actions::DebugActiveAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ToggleLineBreakpointAction"),
        Entry::shortcut_only("切换行断点", || {
            Box::new(crate::debug_actions::ToggleLineBreakpointAction)
        }),
    ));
    out.push((
        id("DebugContinueAction"),
        Entry::shortcut_only("继续运行", || {
            Box::new(crate::debug_actions::DebugContinueAction)
        }),
    ));
    out.push((
        id("DebugStepOverAction"),
        Entry::shortcut_only("单步跳过", || {
            Box::new(crate::debug_actions::DebugStepOverAction)
        }),
    ));
    out.push((
        id("DebugStepInAction"),
        Entry::shortcut_only("单步进入", || {
            Box::new(crate::debug_actions::DebugStepInAction)
        }),
    ));
    out.push((
        id("DebugStepOutAction"),
        Entry::shortcut_only("单步跳出", || {
            Box::new(crate::debug_actions::DebugStepOutAction)
        }),
    ));
    // INF-P1.3c：编辑器 LSP 交互动作（重命名/参数信息/高亮用法，只占键位）。
    out.push((
        id("RenameSymbolAction"),
        Entry::live("重命名符号", &[Place::EditorPopup], || {
            Box::new(crate::editor_actions::RenameSymbolAction)
        }),
    ));
    out.push((
        id("ShowParameterInfoAction"),
        Entry::live("参数信息", &[Place::EditorPopup], || {
            Box::new(crate::editor_actions::ShowParameterInfoAction)
        }),
    ));
    out.push((
        id("HighlightUsagesInFileAction"),
        Entry::live("在文件中高亮用法", &[Place::EditorPopup], || {
            Box::new(crate::editor_actions::HighlightUsagesInFileAction)
        }),
    ));
    // P6.1：运行全部测试（结果写入 Run 控制台）。
    out.push((
        id("RunTestsAction"),
        Entry::shortcut_only("运行全部测试", || {
            Box::new(crate::test_actions::RunTestsAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    // INF-P1.2c：目标构建动作（命令面板 + 快捷键入口；Build 菜单组仍保留占位结构）。
    out.push((
        id("BuildProjectAction"),
        Entry::live("构建项目", MENU_SEARCH, || {
            Box::new(crate::build_actions::BuildProjectAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("RebuildProjectAction"),
        Entry::live("重新构建项目", MENU_SEARCH, || {
            Box::new(crate::build_actions::RebuildProjectAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("CleanProjectAction"),
        Entry::live("清理项目", MENU_SEARCH, || {
            Box::new(crate::build_actions::CleanProjectAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ResetToolWindowLayout"),
        Entry::live("恢复默认布局", MENU_SEARCH, || {
            Box::new(crate::dock::ResetToolWindowLayoutAction)
        }),
    ));
    out
}

/// 顶层 12 组。`window_members` 是窗口组的成员，由调用方注入（Task 11·4 走面板注册表现算）——
/// 槽位序在这里定死，视图层只填内容，窗口组永远排在第 11 位。
pub fn top_level(window_members: Vec<Member>) -> Vec<Group> {
    let file = Group::new(
        id("FileMenu"),
        "文件(F)",
        true,
        vec![
            Member::Group(Group::new(
                id("FileOpenGroup"),
                "",
                false,
                vec![
                    Member::Action(id("NewElementMenu")),
                    Member::Action(id("OpenFile")),
                    Member::Action(id("RecentProjectListGroup")),
                    Member::Action(id("CloseProject")),
                ],
            )),
            Member::Separator,
            // 描述符 `PlatformActions.xml:386` 是 `<group id="FileMenu.RemoteDevelopmentActions"/>`
            // ——没有 `popup` 属性，按本表的口径属"摊平进父级的空容器"；这里却按 spec:148 的实测
            // 建成**一行带标题的 `Member::Action`**（画面上 `连接到远程…` 就是一行可见行）。
            // 11·6 若照描述符改成 `Member::Group(popup = false)` 且子项为空，这一行会凭空消失。
            Member::Action(id("FileMenu.RemoteDevelopmentActions")),
            Member::Separator,
            Member::Group(Group::new(
                id("FileMainSettingsGroup"),
                "",
                false,
                vec![
                    Member::Action(id("ShowSettings")),
                    Member::Action(id("ShowPlugins")),
                ],
            )),
            // 这里三条、`Print` 之后一条，共四条分隔线是照 spec:148 的实测串补的（该串共 10 条
            // `|` / 11 段）：描述符的 `FileMenu` 里只有 6 条，差额是 CLion 侧 add-to-group 自带的线。
            Member::Separator,
            Member::Action(id("CMake.CreateLists")),
            Member::Separator,
            Member::Action(id("FilePropertiesGroup")),
            Member::Separator,
            Member::Action(id("LocalHistory")),
            Member::Separator,
            Member::Action(id("SaveAll")),
            Member::Action(id("Synchronize")),
            Member::Action(id("InvalidateCaches")),
            Member::Separator,
            Member::Action(id("ExportImportGroup")),
            Member::Action(id("TemplateProjectProperties")),
            Member::Action(id("SaveFileAsTemplate")),
            Member::Separator,
            // 2A 已落地（切片 12·3）：`FileExportGroup` 是 popup 组（`PlatformActions.xml:425`
            // `popup="true"`），升成 `Member::Group` 后 `rows()`/`tree()` 才会为它展开二级弹层；
            // 它自己的 stub 行保留——平台上它本身也是一个 ActionGroup 动作行（`isGroupAction()`）。
            Member::Group(Group::new(
                id("FileExportGroup"),
                "导出",
                true,
                vec![Member::Action(id("ExportToHTML"))],
            )),
            Member::Action(id("Print")),
            Member::Separator,
            Member::Action(id("TogglePowerSave")),
            Member::Separator,
            Member::Action(id("Exit")),
        ],
    );
    let placeholder = |name: &str, title: &str| {
        // `unverified:整组待抄` 是本表自有的合成行：平台上没有这个 action，它是 10 个
        // 占位顶层组共用的一行「（成员待抄）」，12·4 钉真 id 时无 id 可钉，前缀保留。
        Group::new(
            id(name),
            title,
            true,
            vec![Member::Action(id("unverified:整组待抄"))],
        )
    };
    vec![
        file,
        placeholder("EditMenu", "编辑(E)"),
        placeholder("ViewMenu", "视图(V)"),
        placeholder("GoToMenu", "导航(N)"),
        placeholder("CodeMenu", "代码(C)"),
        placeholder("RefactoringMenu", "重构(R)"),
        placeholder("BuildMenu", "构建(B)"),
        placeholder("RunMenu", "运行(U)"),
        placeholder("ToolsMenu", "工具(T)"),
        placeholder("VcsGroups", "Git(G)"),
        Group::new(id("WindowMenu"), "窗口(W)", true, window_members),
        placeholder("HelpMenu", "帮助(H)"),
    ]
}

/// 产品目录的声明式动作贡献（`ActionContribution` DTO）：与旧 `entries()` 同源，
/// 经 `ACTION_EP` 注册后可被通用动作模型消费。
pub fn action_contributions() -> Vec<ActionContribution> {
    entries()
        .into_iter()
        .map(|(entry_id, entry)| {
            let mut contribution =
                ActionContribution::new(entry_id.as_str(), entry.text.to_string())
                    .with_places(
                        entry
                            .places
                            .iter()
                            .map(|place| place.action_place().to_string()),
                    )
                    .with_toggle(entry.toggle);
            if let Some(icon) = &entry.icon {
                contribution = contribution.with_icon(icon.to_string());
            }
            if matches!(entry.kind, Kind::Stub) {
                contribution = contribution.as_stub();
            } else {
                contribution = contribution.with_update_thread(ActionUpdateThread::Ui);
            }
            contribution
        })
        .collect()
}

/// 产品目录的声明式组贡献（`ActionGroupContribution` DTO）。
pub fn group_contributions(window_members: Vec<Member>) -> Vec<ActionGroupContribution> {
    top_level(window_members)
        .iter()
        .map(group_to_contribution)
        .collect()
}

fn group_to_contribution(group: &Group) -> ActionGroupContribution {
    ActionGroupContribution::new(group.id.as_str(), group.title.to_string())
        .with_popup(group.popup)
        .with_children(group.children.iter().map(member_to_contribution))
}

fn member_to_contribution(member: &Member) -> ActionMember {
    match member {
        Member::Action(id) => {
            ActionMember::Action(keyide_platform::ui::action::ActionId::new(id.as_str()))
        }
        Member::Group(group) => ActionMember::Group(Box::new(group_to_contribution(group))),
        Member::Separator => ActionMember::Separator,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionRegistry, Kind, present};
    // `ActionRegistry::global` 挂在 `ReadGlobal` 上，而 `use super::*` 只带得进 catalog.rs
    // 自己的那五个名字。
    use gpui_kit::{ReadGlobal, TestAppContext};

    #[gpui_kit::test]
    fn ids_are_unique_across_the_whole_table(cx: &mut TestAppContext) {
        // 重复 id 会被 register 打回，等价断言：装完表之后唯一性成立、条目规模钉死。
        // 走完整 `crate::app::init` 而不是单调 `action::install`：11·4 起 `install` 在没有
        // 全局面板注册表时窗口组退化成空槽（`src/action/mod.rs` 的 `try_global` 分支），
        // 只有全装配才和真机一致，也就只有它配得上"装配后的总数"这一问。
        cx.update(crate::app::init);
        let count = cx.read(|_cx| {
            // install 的失败走 eprintln，这里用"去重前后一样长"复算唯一性。
            let all = entries();
            let mut seen: Vec<&str> = all.iter().map(|(i, _)| i.as_str()).collect();
            let total = seen.len();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), total, "表里有重复 id");
            total
        });
        assert_eq!(
            count, 42,
            "静态表条目总数 = 20 Stub + 2 条 Live（OpenFile/SaveAll）+ 2 条 kit + GotoAction/GoToDefinition + RenameSymbol/ShowParameterInfo/HighlightUsagesInFile + Run/Stop + Debug/单步 + RunTestsAction + 构建/重新构建/清理 + ResetToolWindowLayout（三条 Activate* 自 11·4 起移出本表）"
        );
        // 装配后的总数同样钉住：静态表瘦身与视图层补上是两件事，只数静态表就看不出
        // "删了 3 条却由注册表现算回 9 条"。这里比 install 用的同一批输入（本表的
        // `entries()` + 全局面板注册表经 `views::members` 现算的成员），再逐条回查 install
        // 装好的那份全局 `ActionRegistry`：少登记一条就红。25 + 9 = 34。
        // 最后一道是**绝对条数**：上面那圈 `entry(...).is_some()` 只证"我数出来的都在表里"，
        // 表里多出一条没人数的（或 `views::entries` 与 `views::members` 分叉出第六条）它看不见。
        // 读的是 `ActionRegistry::entry_count`——生产读点在 `install` 末尾那条零条目闸门里。
        let assembled = cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            let panels = crate::plugin::Registry::global(cx);
            let static_entries = entries();
            let mut ids: Vec<&str> = static_entries.iter().map(|(i, _)| i.as_str()).collect();
            let window_members = crate::action::views::members(panels);
            ids.extend(window_members.iter().map(|member| match member {
                Member::Action(action) => action.as_str(),
                _ => panic!("窗口组只该有动作成员"),
            }));
            for &entry_id in &ids {
                assert!(
                    registry.entry(id(entry_id)).is_some(),
                    "装配后全局注册表缺条目 {entry_id}"
                );
            }
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(
                registry.entry_count(),
                ids.len(),
                "注册表条目数必须等于本表静态行 + 窗口组成员，多一条少一条都说明分叉了"
            );
            registry.entry_count()
        });
        assert_eq!(
            assembled, 57,
            "装配后该有 42 条静态 + 15 条按面板注册表现算的 Activate*"
        );
        cx.read(|cx| {
            assert!(
                ActionRegistry::global(cx)
                    .entry(id("ActivateEditorToolWindow"))
                    .is_none(),
                "中心区不是工具窗口，不该被登记成动作"
            );
        });
        // install 之后注册表里落的组数也是可观察量：多一棵、少一棵都说明槽位表被改动了。
        let groups = cx.read(|cx| ActionRegistry::global(cx).groups().len());
        assert_eq!(groups, 12, "装完表注册表就该是钉死的 12 棵顶层组");
    }

    #[test]
    fn every_top_level_group_slot_id_is_paired_with_its_measured_title() {
        // 12 组逐位钉「槽位 id ↔ 中文标题」这一对：只比标题的话，把两组连 id 带标题整对互换
        // 也照样全绿，而槽位 id 正是 11·3 键位表与 11·6 改名批次的主键。
        let groups = top_level(Vec::new());
        let slots: Vec<(&str, &str)> = groups
            .iter()
            .map(|g| {
                let title: &str = g.title.as_ref();
                (g.id.as_str(), title)
            })
            .collect();
        assert_eq!(
            slots,
            [
                ("FileMenu", "文件(F)"),
                ("EditMenu", "编辑(E)"),
                ("ViewMenu", "视图(V)"),
                ("GoToMenu", "导航(N)"),
                ("CodeMenu", "代码(C)"),
                ("RefactoringMenu", "重构(R)"),
                ("BuildMenu", "构建(B)"),
                ("RunMenu", "运行(U)"),
                ("ToolsMenu", "工具(T)"),
                // 第 10 槽的 id 已实测更正（先前是自认的推导值 `Vcs.Import`，那是「启用版本控制
                // 集成」的深子组）：被挂进 MainMenu 的是 `VcsGroups` 本体——
                // `intellij.platform.vcs.impl.jar::META-INF/VcsActions.xml:90` 声明它
                // （`popup="true"`），同组内 `:122` 写 `add-to-group MainMenu after ToolsMenu`；
                // 标题 `Git(G)` 是实测，且该组声明不带 `text=`，显示名来自代码不是 XML（见 spec §11）。
                ("VcsGroups", "Git(G)"),
                ("WindowMenu", "窗口(W)"),
                ("HelpMenu", "帮助(H)"),
            ],
            "槽位 id 与中文标题的配对就是 spec §4.1 的取证，错位要先改 spec"
        );
        // 12 个槽位 id 两两不同：重名会让两棵组合并成一处，菜单栏凭空少一格。
        let mut ids: Vec<&str> = slots.iter().map(|(slot_id, _)| *slot_id).collect();
        let slots_count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), slots_count, "顶层 12 组的槽位 id 必须互不相同");
    }

    #[test]
    fn unverified_ids_are_always_stubs_never_bound() {
        // `unverified:` 是"界面有这行、id 还没钉"的临时标记，绝不允许带动作。
        // 其余四处已在 12·4 钉真 id（NewElementMenu/CMake.CreateLists/LocalHistory/
        // SaveFileAsTemplate），仍是 Stub 行但不再带前缀——这条只守还带前缀的那一行。
        for (entry_id, entry) in entries() {
            if entry_id.as_str().starts_with("unverified:") {
                assert!(
                    matches!(entry.kind, Kind::Stub),
                    "未钉 id 的行不许是 Live: {}",
                    entry_id.as_str()
                );
            }
        }
    }

    #[gpui_kit::test]
    fn stubs_are_visible_in_the_bar_and_the_search_but_grey(cx: &mut TestAppContext) {
        cx.update(crate::action::install);
        cx.read(|cx| {
            // 这一腿是 `the_window_group_starts_empty_and_is_filled_from_the_registry` 名字里
            // "starts empty" 的落点：单独 `action::install`（不走 `app::init`）时
            // `src/action/mod.rs` 里 `install` 取面板注册表的那个 `try_global` 分支（现居 `:298`）
            // 取不到面板注册表，窗口组落空槽。
            // 这一腿守的是装配顺序错了就静默变空槽——生产里 `plugin::install`（src/app.rs:79）
            // 一旦排到 `action::install`（:90）之后，窗口菜单会整条变空而画面不报错，
            // 只有这条断言 + `install` 那句出声拦得住。
            let window = ActionRegistry::global(cx)
                .groups()
                .iter()
                .find(|group| group.id == id("WindowMenu"))
                .expect("12 组里必有窗口组");
            assert!(
                window.children.is_empty(),
                "没有面板注册表时窗口组该退化成空槽（空组照画不消失），实际挂了 {} 条",
                window.children.len()
            );
            let p = present(id("Exit"), Place::MainMenu, cx);
            assert!(p.visible, "菜单里该看得见（spec §1 全列）");
            assert!(!p.enabled, "但点不动");
            assert!(present(id("Exit"), Place::ActionSearch, cx).visible);
            assert!(
                !present(id("kit:ClosePanel"), Place::MainMenu, cx).visible,
                "纯键位动作不进菜单"
            );
        });
    }

    #[gpui_kit::test]
    fn the_window_group_starts_empty_and_is_filled_from_the_registry(cx: &mut TestAppContext) {
        // 名字里的"starts empty"这一腿由上面 `stubs_are_visible_in_the_bar_and_the_search_but_grey`
        // 直接断言：内核测试单独 `action::install` 时没有全局面板注册表，窗口组落空槽
        // （`src/action/mod.rs` 里 `install` 的 `try_global` 分支，现居 `:298`，降级还会出声）；本条则走全装配，
        // 验的是"灌进注册表之后成员真的现算出来了"。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            let window = registry
                .groups()
                .iter()
                .find(|g| g.id == id("WindowMenu"))
                .expect("12 组里必有窗口组");
            let ids: Vec<String> = window
                .children
                .iter()
                .filter_map(|member| match member {
                    Member::Action(action) => Some(action.as_str().to_string()),
                    Member::Separator => None,
                    _ => panic!("窗口组只该有动作成员或分隔线"),
                })
                .collect();
            assert_eq!(
                ids,
                [
                    "ActivateProjectToolWindow",   // alt-1
                    "ActivateStructureToolWindow", // alt-7
                    "ActivateBuildToolWindow",
                    "ActivateCommitToolWindow",
                    "ActivateDatabaseToolWindow",
                    "ActivateDebugToolWindow",
                    "ActivateDiffToolWindow",
                    "ActivateNotificationsToolWindow",
                    "ActivateProblemsToolWindow",
                    "ActivatePullRequestsToolWindow",
                    "ActivatePythonConsoleToolWindow",
                    "ActivateRunToolWindow",
                    "ActivateRustToolWindow",
                    "ActivateTargetsToolWindow",
                    "ActivateTerminalToolWindow", // alt-f12 不算 mnemonic，落字母序
                    "ResetToolWindowLayout",
                ],
                "窗口组成员与顺序必须来自注册表 + 平台比较器"
            );
            assert!(
                !ids.iter().any(|s| s.contains("Editor")),
                "中心区不是工具窗口"
            );
        });
    }

    #[gpui_kit::test]
    fn the_three_live_rows_make_their_dock_actions(cx: &mut TestAppContext) {
        // 三条键位指向的动作自 11·4 起由视图层现算（catalog 里不再手写一份），本条因此成了
        // "现算条目带着对的面板载荷"的集成证明：id 与面板名一一对错就会在界面上"点项目聚焦结构"，故钉死。
        // 走全装配而不单调 install：没有面板注册表就没有这三条（见上一条用例的注释）。
        cx.update(crate::app::init);
        let made: Vec<&'static str> = cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            [
                "ActivateProjectToolWindow",
                "ActivateStructureToolWindow",
                "ActivateTerminalToolWindow",
            ]
            .iter()
            .map(|name| {
                let entry = registry.entry(id(name)).expect("表里必有这条");
                match &entry.kind {
                    Kind::Live { make, enabled } => {
                        assert!(enabled(cx), "{} 的 enabled 该放行", name);
                        // `dyn Action` 的 Debug 只报类型名，看不出面板，故走 as_any 反查载荷。
                        make()
                            .as_any()
                            .downcast_ref::<crate::dock::FocusToolWindow>()
                            .map(|focus| focus.0.0)
                            .unwrap_or_else(|| panic!("{name} 发的不是 FocusToolWindow"))
                    }
                    Kind::Stub => panic!("{name} 不该是 Stub"),
                }
            })
            .collect()
        });
        assert_eq!(
            made,
            ["project", "structure", "terminal"],
            "三条 Activate* 必须各自指向对的面板"
        );
    }

    #[test]
    fn the_table_installs_with_zero_failures() {
        // `install` 的失败只走 eprintln，这里按同一条顺序（先 register 后 contribute）
        // 复算一遍：任何一条返回人话都当场失败——抄表错位就体现在这一句上。
        let mut registry = ActionRegistry::default();
        let mut failures: Vec<String> = Vec::new();
        for (entry_id, entry) in entries() {
            failures.extend(registry.register(entry_id, entry));
        }
        let groups = top_level(Vec::new());
        for group in groups {
            failures.extend(registry.contribute(group));
        }
        assert!(failures.is_empty(), "登记失败: {failures:?}");
        assert_eq!(registry.groups().len(), 12, "顶层就该落 12 组");
        assert_eq!(registry.groups()[0].id, id("FileMenu"), "文件组排第一");
    }

    /// 把一棵组摊成"界面行序列"：`popup = false` 的容器按 Task 11·5 的 `tree()` 语义并进
    /// 父级，popup 子组算一行，分隔线留 `|` 占位——行序、行数、分隔线位置三件事一次钉死。
    fn rows(group: &Group) -> Vec<String> {
        let mut out = Vec::new();
        for member in &group.children {
            match member {
                Member::Separator => out.push("|".to_string()),
                Member::Action(entry_id) => out.push(entry_id.as_str().to_string()),
                Member::Group(child) => {
                    if child.popup {
                        out.push(child.id.as_str().to_string());
                    } else {
                        out.extend(rows(child));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn file_menu_rows_are_pinned_in_measured_order() {
        // 行序与分隔线位置以 spec §8.1 的界面实测为准；描述符的分组按 popup 位摊平。
        let groups = top_level(Vec::new());
        let file = groups.first().expect("顶层第一组是文件");
        assert_eq!(
            rows(file),
            [
                "NewElementMenu",
                "OpenFile",
                "RecentProjectListGroup",
                "CloseProject",
                "|",
                "FileMenu.RemoteDevelopmentActions",
                "|",
                "ShowSettings",
                "ShowPlugins",
                "|",
                "CMake.CreateLists",
                "|",
                "FilePropertiesGroup",
                "|",
                "LocalHistory",
                "|",
                "SaveAll",
                "Synchronize",
                "InvalidateCaches",
                "|",
                "ExportImportGroup",
                "TemplateProjectProperties",
                "SaveFileAsTemplate",
                "|",
                "FileExportGroup",
                "Print",
                "|",
                "TogglePowerSave",
                "|",
                "Exit",
            ],
            "文件菜单的行序就是实测那一列，动一行都要先改 spec"
        );
        // 2A 后 `FileExportGroup` 是 popup 子组，`rows()` 对它 push 的仍是组 id（见函数文档），
        // 故行序与行数不变、`ExportToHTML` 不出现在顶层行序列里。
        assert_eq!(
            rows(file).iter().filter(|r| **r != "|").count(),
            FILE_MENU_ROW_COUNT
        );
    }

    /// spec §8.1 实测串钉的可见行数：11 段共 20 行（不含分隔线）。
    const FILE_MENU_ROW_COUNT: usize = 20;

    #[test]
    fn the_file_menu_has_exactly_the_measured_number_of_rows() {
        // 只数个数的那条只防"多一行/少一行"，钉序那条防不住整段丢失，故单独钉一次。
        let groups = top_level(Vec::new());
        let visible_rows = rows(groups.first().expect("顶层第一组是文件"));
        let visible = visible_rows.iter().filter(|row| *row != "|").count();
        assert_eq!(
            visible, FILE_MENU_ROW_COUNT,
            "文件菜单的可见行数就该是 spec §8.1 的 20 行，少一行即红"
        );
        // 分隔线取**界面实测**的 10 条（spec:148 那条串里 10 个 `|`、11 段），
        // 描述符的 `FileMenu` 直接子项只有 6 条——差的 4 条由 CLion 侧 add-to-group 带进来，
        // 位置在实测串里已经是观测值，故本表照画面钉，不照描述符钉。
        assert_eq!(
            visible_rows.len() - visible,
            10,
            "文件菜单的分隔线就该是 spec:148 实测的那 10 条"
        );
    }

    #[gpui_kit::test]
    fn export_import_group_stays_out_of_the_command_palette(cx: &mut TestAppContext) {
        // `PlatformActions.xml:412` 的 `ExportImportGroup` 钉死，是 12·4 之后唯一还带
        // `searchable="false"` 的行（原第二条 `SaveFileAsTemplate` 已在 12·4 重判回
        // `MENU_SEARCH`，重判口径见 `MENU_ONLY` 的文档注释）。本表只裁组自身这一行，
        // 组内子项的可搜索性未实测，随各组子项的抄表逐条定。
        cx.update(crate::action::install);
        cx.read(|cx| {
            let places = ActionRegistry::global(cx)
                .entry(id("ExportImportGroup"))
                .expect("该行必在表里")
                .places;
            assert_eq!(places, MENU_ONLY, "位集只该有菜单栏");
            assert!(present(id("ExportImportGroup"), Place::MainMenu, cx).visible);
            assert!(
                !present(id("ExportImportGroup"), Place::ActionSearch, cx).visible,
                "不该进命令面板"
            );
            // 12·4 重判的对照组：`SaveFileAsTemplate` 无 `searchable="false"`，与普通行
            // 同用 `MENU_SEARCH`，命令面板里看得见。
            assert_eq!(
                ActionRegistry::global(cx)
                    .entry(id("SaveFileAsTemplate"))
                    .expect("SaveFileAsTemplate 必在表里")
                    .places,
                MENU_SEARCH
            );
            assert!(
                present(id("SaveFileAsTemplate"), Place::ActionSearch, cx).visible,
                "重判后该进命令面板"
            );
            // 原对照组：普通行仍在命令面板里——否则位集被整体误删也测不出来。
            assert_eq!(
                ActionRegistry::global(cx)
                    .entry(id("OpenFile"))
                    .expect("OpenFile 必在表里")
                    .places,
                MENU_SEARCH
            );
            assert!(present(id("OpenFile"), Place::ActionSearch, cx).visible);
        });
    }

    #[gpui_kit::test]
    fn every_file_menu_row_carries_its_measured_text(cx: &mut TestAppContext) {
        // 行序对了还不够，id 与中文文本必须逐行配对——错一行就是"打开…"画成"关闭项目"。
        // spec §8.1 的口径是 20 行：少一行这里就红，不靠只数个数的断言兜底。
        cx.update(crate::action::install);
        let texts: Vec<String> = cx.read(|cx| {
            rows(&top_level(Vec::new())[0])
                .into_iter()
                .filter(|row| row != "|")
                .map(|row| present(id(&row), Place::MainMenu, cx).text.to_string())
                .collect()
        });
        assert_eq!(
            texts,
            [
                "新建(N)",
                "打开(O)…",
                "最近的项目(R)",
                "关闭项目(U)",
                "连接到远程…",
                "设置(I)…",
                "插件…",
                "创建 CMakeLists.txt",
                "文件属性",
                "本地历史记录(U)",
                "全部保存(S)",
                "从磁盘全部重新加载",
                "修复 IDE 使缓存失效…",
                "管理 IDE 设置",
                "新建项目设置",
                "将文件另存为模板(L)…",
                "导出",
                "打印(P)…",
                "省电模式",
                "退出(X)",
            ]
        );
        assert_eq!(texts.len(), FILE_MENU_ROW_COUNT, "文本钉住的就该是 20 行");
    }

    #[test]
    fn only_the_two_flattened_containers_drop_their_popup_bit() {
        // popup 位决定载体怎么画：顶层 12 组全可点开，文件菜单里只有那两个容器摊平。
        // 2A 后 `FileExportGroup` 也成了 `Member::Group`，但它 popup=true 不算摊平容器，
        // 故这里只数 `!child.popup` 的那两个。
        let groups = top_level(Vec::new());
        assert!(
            groups.iter().all(|g| g.popup),
            "顶层 12 组都是可点开的子菜单"
        );
        let containers: Vec<&Group> = groups[0]
            .children
            .iter()
            .filter_map(|member| match member {
                Member::Group(child) if !child.popup => Some(child),
                _ => None,
            })
            .collect();
        assert_eq!(containers.len(), 2, "文件菜单里只有两个非 popup 容器");
        for container in &containers {
            assert!(!container.popup, "{} 该是摊平容器", container.id.as_str());
            assert_eq!(container.title, "", "摊平容器的标题不进界面，不许自创中文");
        }
        assert_eq!(containers[0].id, id("FileOpenGroup"));
        assert_eq!(containers[1].id, id("FileMainSettingsGroup"));
    }
}
