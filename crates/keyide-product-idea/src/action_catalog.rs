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

use std::rc::Rc;

use keyide_platform::ui::action::{
    ActionContribution, ActionGroupContribution, ActionMember, ActionUpdateThread,
};
use keyide_ui::actions::builtin::{
    BuildProjectAction, CleanProjectAction, DebugActiveAction, DebugContinueAction,
    DebugStepInAction, DebugStepOutAction, DebugStepOverAction, GotoAction,
    HighlightUsagesInFileAction, OpenFolderAction, RebuildProjectAction, RenameSymbolAction,
    ResetToolWindowLayoutAction, RunActiveConfigAction, RunTestsAction, SaveAllAction,
    ShowLocalHistoryAction, ShowParameterInfoAction, ShowSettingsAction, StopActiveRunAction,
    ToggleLineBreakpointAction,
};
pub use keyide_ui::actions::builtin::{MENU_ONLY, MENU_SEARCH};
use keyide_ui::actions::kernel::{
    ActionCatalogProvider, ActionId, Entry, Group, Kind, Member, Place, action_catalog_provider,
    install_action_catalog_provider,
};

/// 平台 `searchable` 默认为真 ⇒ 菜单里看得见的行，命令面板也该看得见（spec §7）。
/// 只占键位的库动作不建常量——`Entry::shortcut_only` 内部就是空位集。
/// 平台把 `searchable="false"` 的组行排除出命令面板，本位集就只给这类行用
/// （`ExportImportGroup`）。常量定义在 `keyide_ui::actions::builtin`，这里重导出给产品目录/测试。
pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    // (id, 界面文本, 位集)。id 一律逐字抄描述符；文本逐字抄 spec §8.1；位集逐行写死——
    // 带平台 `searchable="false"` 的只剩 `ExportImportGroup` 一行用 `MENU_ONLY`
    // （12·4 重判 `SaveFileAsTemplate` 的口径见 `MENU_ONLY` 的文档注释），其余用 `MENU_SEARCH`。
    let stubs: &[(&str, &str, &[Place])] = &[
        // —— File / FileOpenGroup（非 popup 组，摊平进文件菜单）
        // 12·4 钉：`intellij.idea.ide.core.jar::intellij.idea.ide.core.xml:48-51`——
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
        // —— File / 其余行（三行的 id 都不在描述符的 `FileMenu` 直接子项里，是 IDEA 侧
        // 别处 add-to-group 挂进来的；12·4 已逐行钉出真 id，出处见各自行内注释）
        // 12·4 钉：`cmake.jar::META-INF/plugin.xml:682-684` 声明，`:358-379` 经
        // `CMake.GeneralProjectActionsGroup` → `CMake.FileMenu` 挂 `FileMenu`
        // （`anchor="after" relative-to-action="FileMainSettingsGroup"`）。
        ("CMake.CreateLists", "创建 CMakeLists.txt", MENU_SEARCH),
        ("FilePropertiesGroup", "文件属性", MENU_SEARCH),
        // 12·4 钉：`IDEAPlugin.xml:536-570`——组本体 `:556`（`popup="true"`），
        // `LocalHistory.MainMenuGroup` `:565-570` 经 `<add-to-group group-id="FileMenu"
        // relative-to-action="SaveAll" anchor="before"/>`（`:569`）挂入。标题沿用 spec §8.1
        // 实测串「本地历史记录(U)」；bundle 键 `group.LocalHistory.text=本地历史记录(_H)`
        // 与实测不符，取实测（裁定 R9）。INF-P1.4c 已升为 Live：保持文件菜单行位不变，
        // 点击直接打开 IDEA 风格本地历史窗口（活动文件历史 / 工程最近更改）。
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
                "OpenFile" => Entry::live(*text, places, || Box::new(OpenFolderAction)),
                "SaveAll" => Entry::live(*text, places, || Box::new(SaveAllAction)),
                "ShowSettings" => Entry::live(*text, places, || Box::new(ShowSettingsAction)),
                // INF-P1.4c：本地历史窗口（本地历史记录(U)）已接入真实服务与 UI。
                "LocalHistory" => Entry::live(*text, places, || Box::new(ShowLocalHistoryAction)),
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
            Box::new(keyide_ui::kit::component::dock::ClosePanel)
        }),
    ));
    out.push((
        id("kit:ToggleZoom"),
        Entry::shortcut_only("最大化/还原停靠区", || {
            Box::new(keyide_ui::kit::component::dock::ToggleZoom)
        }),
    ));
    // 命令面板入口（12·2）。文本逐字抄 `localization-zh.jar` 的
    // `action.GotoAction.text=查找操作(_F)…`（助记符按本仓库惯例写成 `(F)`）；
    // 键位出处 `$default.xml:270-272` 的 control shift A。裁定 R10：平台同样不把它放进
    // 任何位集，只占键位，故照 `kit:` 两行走 `shortcut_only`——菜单栏与面板候选都不见它，
    // 面板的候选行来自 `search::candidates`，它不在其中。
    out.push((
        id("GotoAction"),
        Entry::shortcut_only("查找操作(F)…", || Box::new(GotoAction)),
    ));
    // P3：转到定义（gpui-kit 编辑器动作，LSP DefinitionProvider 在焦点编辑器内消费）。
    out.push((
        id("GoToDefinition"),
        Entry::shortcut_only("转到定义", || {
            Box::new(keyide_ui::kit::component::input::GoToDefinition)
        }),
    ));
    // P5：运行活动配置 / 停止运行（标题栏绿色按钮与键位共用）。
    out.push((
        id("RunActiveConfigAction"),
        Entry::shortcut_only("运行活动配置", || Box::new(RunActiveConfigAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("StopActiveRunAction"),
        Entry::shortcut_only("停止运行", || Box::new(StopActiveRunAction)),
    ));
    // P5：调试与单步（标题栏调试按钮 / 编辑器断点 / Continue/Step 键位）。
    out.push((
        id("DebugActiveAction"),
        Entry::shortcut_only("调试活动配置", || Box::new(DebugActiveAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ToggleLineBreakpointAction"),
        Entry::shortcut_only("切换行断点", || Box::new(ToggleLineBreakpointAction)),
    ));
    out.push((
        id("DebugContinueAction"),
        Entry::shortcut_only("继续运行", || Box::new(DebugContinueAction)),
    ));
    out.push((
        id("DebugStepOverAction"),
        Entry::shortcut_only("单步跳过", || Box::new(DebugStepOverAction)),
    ));
    out.push((
        id("DebugStepInAction"),
        Entry::shortcut_only("单步进入", || Box::new(DebugStepInAction)),
    ));
    out.push((
        id("DebugStepOutAction"),
        Entry::shortcut_only("单步跳出", || Box::new(DebugStepOutAction)),
    ));
    // INF-P1.3c：编辑器 LSP 交互动作（重命名/参数信息/高亮用法，只占键位）。
    out.push((
        id("RenameSymbolAction"),
        Entry::live("重命名符号", &[Place::EditorPopup], || {
            Box::new(RenameSymbolAction)
        }),
    ));
    out.push((
        id("ShowParameterInfoAction"),
        Entry::live("参数信息", &[Place::EditorPopup], || {
            Box::new(ShowParameterInfoAction)
        }),
    ));
    out.push((
        id("HighlightUsagesInFileAction"),
        Entry::live("在文件中高亮用法", &[Place::EditorPopup], || {
            Box::new(HighlightUsagesInFileAction)
        }),
    ));
    // P6.1：运行全部测试（结果写入 Run 控制台）。
    out.push((
        id("RunTestsAction"),
        Entry::shortcut_only("运行全部测试", || Box::new(RunTestsAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    // INF-P1.2c：目标构建动作（命令面板 + 快捷键入口；Build 菜单组仍保留占位结构）。
    out.push((
        id("BuildProjectAction"),
        Entry::live("构建项目", MENU_SEARCH, || Box::new(BuildProjectAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("RebuildProjectAction"),
        Entry::live("重新构建项目", MENU_SEARCH, || {
            Box::new(RebuildProjectAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("CleanProjectAction"),
        Entry::live("清理项目", MENU_SEARCH, || Box::new(CleanProjectAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ResetToolWindowLayout"),
        Entry::live("恢复默认布局", MENU_SEARCH, || {
            Box::new(ResetToolWindowLayoutAction)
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
            // `|` / 11 段）：描述符的 `FileMenu` 里只有 6 条，差额是 IDEA 侧 add-to-group 自带的线。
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

/// IDEA 动作目录提供者。
pub struct IdeaActionCatalog;

impl ActionCatalogProvider for IdeaActionCatalog {
    fn entries(&self) -> Vec<(ActionId, Entry)> {
        entries()
    }

    fn top_level(&self, window_members: Vec<Member>) -> Vec<Group> {
        top_level(window_members)
    }
}

pub fn provider() -> Rc<dyn ActionCatalogProvider> {
    Rc::new(IdeaActionCatalog)
}

pub fn install(cx: &mut keyide_ui::kit::App) {
    install_action_catalog_provider(cx, provider());
}

pub fn install_if_missing(cx: &mut keyide_ui::kit::App) {
    if action_catalog_provider(cx).is_none() {
        install(cx);
    }
}
