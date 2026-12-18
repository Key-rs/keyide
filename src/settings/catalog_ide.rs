//! 设置目录：外观与行为、编辑器、版本控制、MCP 服务器（P7.1）。

use super::catalog::{group, leaf, live};
use super::tree::{NodeKind, TreeNode};

const DESC_APPEARANCE: &str = "自定义 IDE 外观与行为: 更改主题和字体大小，调整按键映射，配置插件和系统设置(例如密码策略、HTTP 代理和更新)。";
const DESC_EDITOR: &str = "通过更改字体、高亮显示样式、缩进等个性化源代码的外观。自定义编辑器，从行号、文本光标位置和标签页到源代码检查、设置模板和文件编码。";
const DESC_PROOFREAD: &str = "为在 IDE 中写入的文本配置拼写和语法检查";
const DESC_VCS: &str = "配置与项目中使用的版本控制相关的设置";
const DESC_MCP: &str = "配置 AI 智能体及其使用的工具，例如 MCP 服务器和技能";

pub(super) fn appearance() -> TreeNode {
    group(
        "group.appearance",
        "外观与行为",
        DESC_APPEARANCE,
        vec![
            live(
                "look-feel",
                "外观",
                "自定义界面主题、编辑器语法配色方案、图标主题与界面语言。",
                NodeKind::Appearance,
                "外观 主题 theme 语法配色 syntax 图标主题 icon i18n 语言 language",
            ),
            leaf("accessibility", "可访问性"),
            leaf("menus-toolbars", "菜单与工具栏"),
            group(
                "system-settings",
                "系统设置",
                "配置更新、数据共享、日期格式、语言和区域、代理、证书与密码。",
                vec![
                    leaf("system-settings.updates", "更新"),
                    leaf("system-settings.privacy", "数据共享"),
                    leaf("system-settings.date-format", "日期格式"),
                    leaf("system-settings.language-region", "语言和区域"),
                    leaf("system-settings.certificates", "服务器证书"),
                    leaf("system-settings.http-proxy", "HTTP 代理"),
                    leaf("system-settings.passwords", "密码"),
                    leaf("system-settings.elevation", "进程提升"),
                    leaf("system-settings.trusted-hosts", "可信主机"),
                ],
            ),
            leaf("file-colors", "文件颜色"),
            leaf("scopes", "作用域"),
            leaf("notifications", "通知"),
            leaf("data-editors", "数据编辑器和查看器"),
            leaf("trusted-locations", "受信任的位置"),
            leaf("required-plugins", "必需插件"),
            leaf("quick-lists", "快速列表"),
            leaf("path-variables", "路径变量"),
            leaf("presentation-assistant", "Presentation Assistant"),
        ],
    )
}

pub(super) fn editor() -> TreeNode {
    group(
        "group.editor",
        "编辑器",
        DESC_EDITOR,
        vec![
            group(
                "editor.general",
                "常规",
                "配置编辑器常规行为、控制台、自动导入、路径导航与粘性行。",
                vec![
                    leaf("editor.general.console", "控制台"),
                    leaf("editor.general.import", "自动导入"),
                    leaf("editor.general.breadcrumbs", "路径导航"),
                    leaf("editor.general.sticky-lines", "粘性行"),
                ],
            ),
            leaf("editor.code", "代码编辑"),
            group(
                "editor.font",
                "字体",
                "配置编辑器字体、字号与行距。",
                vec![leaf("editor.console-font", "控制台字体")],
            ),
            leaf("editor.colors", "配色方案"),
            leaf("editor.code-style", "代码样式"),
            leaf("editor.inspections", "检查"),
            leaf("editor.templates", "文件和代码模板"),
            leaf("editor.encoding", "文件编码"),
            leaf("editor.live-templates", "实时模板"),
            leaf("editor.file-types", "文件类型"),
            leaf("editor.copyright", "版权"),
            group(
                "editor.inlay-hints",
                "嵌入提示",
                "配置编辑器内联提示（C/C++ 等）。",
                vec![leaf("editor.inlay-hints.cpp", "C/C++")],
            ),
            leaf("editor.emmet", "Emmet"),
            leaf("editor.todo", "TODO"),
            leaf("editor.textmate", "TextMate 捆绑包"),
            leaf("editor.intentions", "意图"),
            group(
                "group.editor.proofread",
                "自然语言",
                DESC_PROOFREAD,
                vec![
                    leaf("editor.spelling", "拼写"),
                    leaf("editor.grazi", "语法和风格"),
                ],
            ),
            leaf("editor.language-injection", "语言注入"),
            leaf("editor.duplicates", "重复项"),
            leaf("editor.reader-mode", "阅读器模式"),
        ],
    )
}

pub(super) fn vcs() -> TreeNode {
    group(
        "vcs",
        "版本控制",
        DESC_VCS,
        vec![
            leaf("vcs.commit", "提交"),
            leaf("vcs.shelf", "搁置"),
            leaf("vcs.file-status-colors", "文件状态颜色"),
            leaf("vcs.log", "日志"),
            leaf("vcs.changelist", "更改列表"),
            leaf("vcs.mapping", "目录映射"),
            leaf("vcs.confirmation", "确认"),
            leaf("vcs.issue-navigation", "问题导航"),
            leaf("vcs.git", "Git"),
            leaf("vcs.github", "GitHub"),
            leaf("vcs.gitlab", "GitLab"),
            leaf("vcs.perforce", "Perforce"),
        ],
    )
    .with_keywords("vcs 版本控制 git github gitlab perforce 提交 搁置 日志 目录映射")
}

pub(super) fn mcp() -> TreeNode {
    group(
        "group.mcp",
        "MCP 服务器",
        DESC_MCP,
        vec![
            group(
                "ai.air",
                "Air",
                "配置 Air 智能体的界面、会话、存储与工具。",
                vec![
                    leaf("ai.air.agent-ui", "智能体 UI"),
                    leaf("ai.air.accounts", "帐户"),
                    leaf("ai.air.mcp-servers", "MCP 服务器"),
                    leaf("ai.air.sessions", "会话"),
                    leaf("ai.air.terminal-sessions", "Terminal Sessions"),
                    leaf("ai.air.storage", "存储"),
                    leaf("ai.air.advanced", "Advanced"),
                    leaf("ai.air.local-apps", "Local Apps"),
                    leaf("ai.air.worktree", "工作树"),
                    leaf("ai.air.commit-message", "提交消息"),
                    leaf("ai.air.chat", "聊天"),
                    leaf("ai.air.remote-control", "远程控制"),
                    leaf("ai.air.hooks", "钩子"),
                ],
            ),
            group(
                "ai.mcp-server",
                "MCP 服务器",
                "配置 MCP 服务器与公开给智能体使用的工具。",
                vec![leaf("ai.mcp-server.tools", "公开的工具")],
            ),
            leaf("ai.skills", "技能"),
        ],
    )
    .with_keywords("ai mcp air 智能体 技能 服务器")
}
