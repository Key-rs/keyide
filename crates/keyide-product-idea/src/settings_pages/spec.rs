//! 通用设置叶页的选项描述（R3-03）：每个 IDEA 目录叶页至少有一组真实控件
//! （复选框 / 单选组 / 数字 / 文本 / 路径 / 下拉），带默认值、范围校验与持久化 key。
//!
//! 选项按页 id 与所属分组给出；默认值取 IDEA 常见默认（如自动检测开启、4 空格缩进、
//! UTF-8、超时 30s）。持久化 key 形如 `idea.settings.<page_id>.<option_key>`（应用作用域）。

#[derive(Clone, Copy, Debug)]
pub enum OptionKind {
    Bool {
        default: bool,
    },
    Int {
        default: i64,
        min: i64,
        max: i64,
    },
    Text {
        default: &'static str,
        placeholder: &'static str,
        required: bool,
    },
    Path {
        default: &'static str,
        placeholder: &'static str,
        required: bool,
    },
    Choice {
        default: &'static str,
        choices: &'static [&'static str],
    },
}

#[derive(Clone, Copy, Debug)]
pub struct OptionSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: OptionKind,
}

#[derive(Clone, Debug)]
pub struct SectionSpec {
    pub title: &'static str,
    #[allow(dead_code)]
    pub description: &'static str,
    pub options: Vec<OptionSpec>,
}

fn b(key: &'static str, label: &'static str, help: &'static str, default: bool) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Bool { default },
    }
}

fn i(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: i64,
    min: i64,
    max: i64,
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Int { default, min, max },
    }
}

fn t(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: &'static str,
    placeholder: &'static str,
    required: bool,
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Text {
            default,
            placeholder,
            required,
        },
    }
}

fn p(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: &'static str,
    placeholder: &'static str,
    required: bool,
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Path {
            default,
            placeholder,
            required,
        },
    }
}

fn c(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: &'static str,
    choices: &'static [&'static str],
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Choice { default, choices },
    }
}

fn sec(title: &'static str, description: &'static str, options: Vec<OptionSpec>) -> SectionSpec {
    SectionSpec {
        title,
        description,
        options,
    }
}

const ON_OFF_AUTO: &[&str] = &["自动检测", "始终启用", "禁用"];
const LOG_LEVELS: &[&str] = &["错误", "警告", "信息", "调试"];

/// 一页的选项分组；按 id 精确/前缀匹配，未知页走通用模板（仍为真实控件）。
pub fn page_spec(id: &str, title: &str, parent: &str, root: &str) -> Vec<SectionSpec> {
    if let Some(sections) = super::fixture_specs::fixture_spec(id) {
        return sections;
    }
    match id {
        // ---------------------------------------------------------- 外观与行为
        "accessibility" => vec![sec(
            "辅助功能",
            "调整界面对辅助技术的支持与对比度。",
            vec![
                b(
                    "high_contrast",
                    "启用高对比度模式",
                    "提高文字与背景的对比度。",
                    false,
                ),
                b(
                    "screen_reader",
                    "支持屏幕阅读器",
                    "为控件输出无障碍名称与状态。",
                    false,
                ),
                c(
                    "mnemonic_underline",
                    "菜单助记符下划线",
                    "何时显示菜单快捷键下划线。",
                    "始终显示",
                    &["始终显示", "按 Alt 时显示", "从不显示"],
                ),
                i("caret_width", "文本光标粗细（px）", "范围 1–5。", 1, 1, 5),
            ],
        )],
        "menus-toolbars" => vec![sec(
            "菜单与工具栏",
            "控制主菜单与工具栏的显示方式。",
            vec![
                b(
                    "show_main_menu",
                    "在主工具栏中显示主菜单",
                    "合并态显示 12 组顶部菜单。",
                    false,
                ),
                b(
                    "toolbar_labels",
                    "工具栏按钮显示文字",
                    "在图标旁显示动作标题。",
                    false,
                ),
                b(
                    "menu_icons",
                    "菜单项显示图标",
                    "为菜单动作渲染 16px 图标槽。",
                    true,
                ),
                i(
                    "submenu_delay_ms",
                    "子菜单展开延迟（ms）",
                    "范围 0–1000。",
                    120,
                    0,
                    1000,
                ),
            ],
        )],
        "system-settings.updates" => vec![sec(
            "更新策略",
            "配置 IDE 与插件的更新检查。",
            vec![
                b(
                    "check_automatically",
                    "自动检查更新",
                    "启动后定期检查可用更新。",
                    true,
                ),
                c(
                    "channel",
                    "更新渠道",
                    "选择接收稳定版还是抢先版。",
                    "稳定版",
                    &["稳定版", "抢先体验版"],
                ),
                i(
                    "interval_hours",
                    "检查间隔（小时）",
                    "范围 1–720。",
                    24,
                    1,
                    720,
                ),
                p(
                    "download_dir",
                    "更新下载目录",
                    "留空使用系统临时目录。",
                    "",
                    "例如 C:\\Users\\Public\\Updates",
                    false,
                ),
            ],
        )],
        "system-settings.privacy" => vec![sec(
            "数据共享",
            "选择是否向厂商发送匿名使用数据。",
            vec![
                b(
                    "usage_stats",
                    "发送匿名使用统计",
                    "默认关闭，不收集个人数据。",
                    false,
                ),
                b(
                    "crash_reports",
                    "发送崩溃报告",
                    "崩溃时附带堆栈与诊断信息。",
                    false,
                ),
                c(
                    "consent",
                    "数据共享级别",
                    "控制诊断数据范围。",
                    "仅错误",
                    &["不共享", "仅错误", "完整诊断"],
                ),
            ],
        )],
        "system-settings.date-format" => vec![sec(
            "日期与时间",
            "配置时间戳、日志与历史记录中显示的日期格式。",
            vec![
                c(
                    "format",
                    "日期格式",
                    "选择内置格式或自定义。",
                    "系统默认",
                    &["系统默认", "ISO-8601", "自定义"],
                ),
                t(
                    "custom_pattern",
                    "自定义格式",
                    "使用 yyyy-MM-dd HH:mm 风格模式。",
                    "yyyy-MM-dd HH:mm",
                    "yyyy-MM-dd HH:mm",
                    false,
                ),
                b(
                    "twenty_four_hour",
                    "使用 24 小时制",
                    "关闭则使用 12 小时制。",
                    true,
                ),
                b(
                    "show_timezone",
                    "显示时区",
                    "在时间戳后追加时区偏移。",
                    false,
                ),
            ],
        )],
        "system-settings.language-region" => vec![sec(
            "语言与区域",
            "界面语言与默认区域设置（下一次启动生效）。",
            vec![
                c(
                    "language",
                    "界面语言",
                    "选择 IDE 界面语言。",
                    "简体中文",
                    &["简体中文", "English"],
                ),
                c(
                    "region",
                    "区域",
                    "影响数字与日期格式。",
                    "中国",
                    &["中国", "美国", "英国", "日本"],
                ),
                t(
                    "fallback_locale",
                    "回退语言",
                    "缺失翻译时使用的语言。",
                    "en-US",
                    "en-US",
                    true,
                ),
            ],
        )],
        "system-settings.certificates" => vec![sec(
            "服务器证书",
            "配置自定义服务器证书与吊销检查。",
            vec![
                b(
                    "trust_custom",
                    "信任自定义证书",
                    "允许导入自签名证书。",
                    false,
                ),
                p(
                    "store_path",
                    "证书存储路径",
                    "留空使用系统证书库。",
                    "",
                    "例如 C:\\certs\\ca.pem",
                    false,
                ),
                b(
                    "check_revocation",
                    "检查证书吊销状态",
                    "连接时校验证书吊销列表。",
                    true,
                ),
            ],
        )],
        "system-settings.http-proxy" => vec![sec(
            "HTTP 代理",
            "配置 IDE 网络请求使用的代理服务器。",
            vec![
                c(
                    "mode",
                    "代理模式",
                    "选择代理方式。",
                    "无代理",
                    &["无代理", "自动检测", "手动"],
                ),
                t(
                    "host",
                    "主机",
                    "代理服务器地址。",
                    "localhost",
                    "proxy.example.com",
                    false,
                ),
                i("port", "端口", "范围 1–65535。", 8080, 1, 65535),
                b(
                    "auth",
                    "需要身份验证",
                    "使用凭据管理器中的代理用户名和密码。",
                    false,
                ),
            ],
        )],
        "system-settings.passwords" => vec![sec(
            "密码设置",
            "控制密码的保存与锁定方式。",
            vec![
                c(
                    "storage",
                    "保存方式",
                    "选择密码存储后端。",
                    "系统密钥链",
                    &["系统密钥链", "IDE 加密存储", "不保存"],
                ),
                i(
                    "lock_minutes",
                    "空闲锁定时间（分钟）",
                    "范围 1–240。",
                    30,
                    1,
                    240,
                ),
                b(
                    "remember_session",
                    "会话期间记住密码",
                    "关闭窗口后清除内存中的密码。",
                    true,
                ),
            ],
        )],
        "system-settings.elevation" => vec![sec(
            "进程提升",
            "配置需要管理员权限时的行为。",
            vec![
                b(
                    "confirm",
                    "提升前请求确认",
                    "执行需要提升的操作前弹出确认。",
                    true,
                ),
                b(
                    "allow_scripts",
                    "允许脚本请求提升",
                    "仅对受信任位置生效。",
                    false,
                ),
                i(
                    "timeout_seconds",
                    "提升请求超时（秒）",
                    "范围 5–600。",
                    60,
                    5,
                    600,
                ),
            ],
        )],
        "system-settings.trusted-hosts" => vec![sec(
            "可信主机",
            "列出可自动连接并信任的内网主机。",
            vec![
                t(
                    "hosts",
                    "受信任主机",
                    "以逗号分隔的主机名列表。",
                    "localhost,127.0.0.1",
                    "localhost,192.168.1.10",
                    false,
                ),
                b(
                    "require_https",
                    "强制 HTTPS",
                    "拒绝可信主机的明文连接。",
                    true,
                ),
                b(
                    "allow_self_signed",
                    "允许自签名证书",
                    "仅对列表内主机生效。",
                    false,
                ),
            ],
        )],
        "file-colors" => vec![sec(
            "文件颜色",
            "配置工程视图中文件名的状态颜色。",
            vec![
                b(
                    "override",
                    "覆盖默认颜色",
                    "启用后使用下方颜色配置。",
                    false,
                ),
                c(
                    "scheme",
                    "颜色方案",
                    "跟随主题或使用固定颜色。",
                    "跟随主题",
                    &["跟随主题", "经典", "高对比度"],
                ),
                t(
                    "modified_color",
                    "已修改文件颜色",
                    "十六进制颜色值。",
                    "#4E9D6C",
                    "#4E9D6C",
                    true,
                ),
                t(
                    "unversioned_color",
                    "未版本控制文件颜色",
                    "十六进制颜色值。",
                    "#C54E58",
                    "#C54E58",
                    true,
                ),
            ],
        )],
        "scopes" => vec![sec(
            "作用域",
            "定义用于检查、搜索与重构的作用域。",
            vec![
                b(
                    "highlight",
                    "高亮作用域文件",
                    "在工程视图中显示作用域匹配。",
                    true,
                ),
                t(
                    "default_scope",
                    "默认作用域模式",
                    "文件通配符表达式。",
                    "project files",
                    "src/**",
                    false,
                ),
                i(
                    "max_files",
                    "最大匹配文件数",
                    "范围 100–100000。",
                    5000,
                    100,
                    100000,
                ),
            ],
        )],
        "notifications" => vec![sec(
            "通知",
            "控制气泡通知、声音与静默模式。",
            vec![
                b(
                    "popups",
                    "显示气泡通知",
                    "在 IDE 右上角显示通知气泡。",
                    true,
                ),
                i(
                    "timeout_seconds",
                    "气泡停留时间（秒）",
                    "范围 2–60。",
                    8,
                    2,
                    60,
                ),
                b("sound", "播放提示音", "重要通知到达时播放声音。", false),
                b("silent_mode", "静默模式", "暂时隐藏所有非错误通知。", false),
            ],
        )],
        "data-editors" => vec![sec(
            "数据编辑器",
            "配置表格、CSV 与数据库结果视图。",
            vec![
                b(
                    "detect_delimiter",
                    "自动检测分隔符",
                    "打开 CSV 时自动解析分隔符。",
                    true,
                ),
                t(
                    "null_text",
                    "空值显示文本",
                    "在结果表格中代表 NULL 的文本。",
                    "NULL",
                    "NULL",
                    true,
                ),
                i("page_size", "每页行数", "范围 10–10000。", 500, 10, 10000),
            ],
        )],
        "trusted-locations" => vec![sec(
            "受信任位置",
            "配置工程打开时的安全限制。",
            vec![
                b(
                    "trust_on_open",
                    "启动时信任已打开工程",
                    "关闭后每次打开工程都需要确认。",
                    false,
                ),
                t(
                    "trusted_paths",
                    "受信任的路径列表",
                    "每行一个目录。",
                    "",
                    "例如 D:\\Projects",
                    false,
                ),
                b(
                    "disable_terminal_untrusted",
                    "未受信任时禁用终端",
                    "阻止在未受信任工程中执行命令。",
                    true,
                ),
            ],
        )],
        "required-plugins" => vec![sec(
            "必需插件",
            "配置启动时自动安装与检查的插件。",
            vec![
                b(
                    "auto_install",
                    "自动安装必需插件",
                    "打开工程时安装缺失的必需插件。",
                    true,
                ),
                t(
                    "required_ids",
                    "必需插件 ID",
                    "以逗号分隔的插件标识。",
                    "",
                    "例如 idea.plugin.a, idea.plugin.b",
                    false,
                ),
                b(
                    "check_compatibility",
                    "检查版本兼容性",
                    "不兼容时阻止安装并提示。",
                    true,
                ),
            ],
        )],
        "quick-lists" => vec![sec(
            "快速列表",
            "配置弹窗中的最近使用项与尺寸。",
            vec![
                b(
                    "show_recent",
                    "显示最近使用的项",
                    "在快速列表顶部显示最近项。",
                    true,
                ),
                i("max_recent", "最近项数量", "范围 1–50。", 10, 1, 50),
                i(
                    "popup_width",
                    "弹窗宽度（px）",
                    "范围 200–1200。",
                    500,
                    200,
                    1200,
                ),
            ],
        )],
        "path-variables" => vec![sec(
            "路径变量",
            "定义可在配置中引用的路径变量（每行 `$名称$=路径`）。",
            vec![
                t(
                    "variables",
                    "路径变量列表",
                    "每行一个变量定义。",
                    "$PROJECT_DIR$=.",
                    "$PROJECT_DIR$=.",
                    false,
                ),
                b(
                    "resolve_symlinks",
                    "解析符号链接",
                    "解析变量时展开链接目标。",
                    false,
                ),
                b(
                    "ignore_case",
                    "忽略大小写",
                    "在 Windows 路径比较时忽略大小写。",
                    true,
                ),
            ],
        )],
        "presentation-assistant" => vec![sec(
            "Presentation Assistant",
            "在演示或录屏时显示快捷键与动作名。",
            vec![
                b(
                    "enabled",
                    "显示按键提示",
                    "屏幕下方显示最近执行的按键与动作。",
                    false,
                ),
                i(
                    "duration_ms",
                    "提示持续时间（ms）",
                    "范围 500–10000。",
                    3000,
                    500,
                    10000,
                ),
                i("font_size", "提示字体大小", "范围 10–32。", 14, 10, 32),
                c(
                    "position",
                    "显示位置",
                    "选择提示出现的位置。",
                    "底部居中",
                    &["底部居中", "顶部居中", "右下角", "左下角"],
                ),
            ],
        )],

        // ---------------------------------------------------------- 编辑器
        "editor.general.console" => vec![sec(
            "控制台常规",
            "配置运行与调试控制台的滚动缓冲与显示。",
            vec![
                i(
                    "buffer_lines",
                    "控制台缓冲行数",
                    "范围 100–100000。",
                    2000,
                    100,
                    100000,
                ),
                b("wrap", "自动换行", "长输出在控制台内换行。", true),
                b(
                    "highlight_errors",
                    "高亮错误输出",
                    "将 stderr 错误行标红。",
                    true,
                ),
            ],
        )],
        "editor.general.import" => vec![sec(
            "自动导入",
            "配置代码补全时自动添加的 import 语句。",
            vec![
                b(
                    "auto_import",
                    "补全时自动导入",
                    "接受补全后插入 import。",
                    true,
                ),
                b(
                    "merge_imports",
                    "合并相同导入",
                    "合并来自同一模块的导入项。",
                    true,
                ),
                t(
                    "exclude",
                    "排除的包",
                    "以逗号分隔的包名前缀。",
                    "",
                    "例如 java.awt, kotlinx.coroutines",
                    false,
                ),
            ],
        )],
        "editor.general.breadcrumbs" => vec![sec(
            "路径导航",
            "在编辑器顶部或底部显示文件结构导航。",
            vec![
                b("show", "显示路径导航", "在编辑器中显示面包屑。", true),
                c(
                    "placement",
                    "位置",
                    "选择路径导航放置的位置。",
                    "顶部",
                    &["顶部", "底部"],
                ),
                b(
                    "show_members",
                    "显示方法与类",
                    "在面包屑中包含符号成员。",
                    true,
                ),
            ],
        )],
        "editor.general.sticky-lines" => vec![sec(
            "粘性行",
            "滚动时固定显示当前作用域的方法或类声明。",
            vec![
                b("enabled", "启用粘性行", "滚动编辑器时显示粘性行。", true),
                i("max_lines", "最大粘性行数", "范围 1–20。", 5, 1, 20),
                c(
                    "scope",
                    "显示范围",
                    "选择粘性行包含的语法结构。",
                    "当前作用域与父级",
                    &["仅当前作用域", "当前作用域与父级", "全部外层结构"],
                ),
            ],
        )],
        "editor.code" => vec![sec(
            "代码编辑",
            "编辑器通用编码行为。",
            vec![
                b("line_numbers", "显示行号", "在行号槽显示行号。", true),
                b(
                    "code_folding",
                    "启用代码折叠",
                    "允许折叠代码块与注释。",
                    true,
                ),
                b(
                    "show_whitespaces",
                    "显示空白字符",
                    "将空格与制表符可视化。",
                    false,
                ),
                i(
                    "caret_blink_ms",
                    "光标闪烁周期（ms）",
                    "范围 200–2000。",
                    500,
                    200,
                    2000,
                ),
            ],
        )],
        "editor.console-font" => vec![sec(
            "控制台字体",
            "配置运行控制台使用的等宽字体。",
            vec![
                p(
                    "family",
                    "字体",
                    "系统字体名称，留空使用编辑器字体。",
                    "",
                    "例如 JetBrains Mono",
                    false,
                ),
                i("size", "字号", "范围 8–36。", 13, 8, 36),
                i("line_height", "行高", "范围 12–60。", 18, 12, 60),
            ],
        )],
        "editor.colors" => vec![sec(
            "配色方案",
            "选择语法高亮与编辑器颜色方案。",
            vec![
                c(
                    "scheme",
                    "配色方案",
                    "选择内置方案。",
                    "跟随主题",
                    &["跟随主题", "Islands Dark", "ManyIslands Light", "高对比度"],
                ),
                b(
                    "semantic_highlighting",
                    "启用语义高亮",
                    "根据符号语义着色。",
                    true,
                ),
                b(
                    "inherited",
                    "继承默认颜色",
                    "未指定颜色的元素使用默认方案。",
                    true,
                ),
            ],
        )],
        "editor.code-style" => vec![sec(
            "代码样式",
            "配置缩进、制表符与代码风格。",
            vec![
                c(
                    "language",
                    "语言",
                    "选择要配置的语言。",
                    "自动",
                    &["自动", "Rust", "C/C++", "Python", "JavaScript"],
                ),
                i("indent_size", "缩进大小", "范围 1–16。", 4, 1, 16),
                b("use_tabs", "使用制表符缩进", "关闭则使用空格。", false),
                b(
                    "detect_indent",
                    "自动检测缩进",
                    "打开文件时根据内容推断缩进。",
                    true,
                ),
            ],
        )],
        "editor.inspections" => vec![sec(
            "检查",
            "配置代码检查与问题高亮级别。",
            vec![
                b("enabled", "启用代码检查", "分析代码并报告问题。", true),
                c(
                    "highlight_level",
                    "高亮级别",
                    "选择编辑器显示的问题级别。",
                    "所有问题",
                    &["无", "仅语法", "所有问题"],
                ),
                b("on_the_fly", "实时检查", "编辑时在后台运行检查。", true),
                t(
                    "profile",
                    "检查配置文件",
                    "留空使用工程默认配置。",
                    "",
                    "例如 Default",
                    false,
                ),
            ],
        )],
        "editor.templates" => vec![sec(
            "文件和代码模板",
            "配置新建文件时套用的模板。",
            vec![
                t(
                    "default_template",
                    "默认模板",
                    "新建文件使用的初始内容。",
                    "",
                    "例如 fn main() { }",
                    false,
                ),
                b(
                    "show_tips",
                    "显示模板提示",
                    "新建文件时显示模板方案选择。",
                    true,
                ),
            ],
        )],
        "editor.encoding" => vec![sec(
            "文件编码",
            "配置打开与保存文件时使用的默认编码。",
            vec![
                t(
                    "default_encoding",
                    "默认编码",
                    "例如 UTF-8。",
                    "UTF-8",
                    "UTF-8",
                    true,
                ),
                b("detect", "自动检测编码", "根据文件内容推断编码。", true),
                b(
                    "strip_bom",
                    "保存时移除 BOM",
                    "写入文件时去掉字节顺序标记。",
                    false,
                ),
            ],
        )],
        "editor.live-templates" => vec![sec(
            "实时模板",
            "配置代码片段模板的展开方式。",
            vec![
                b(
                    "enabled",
                    "启用实时模板",
                    "输入缩写后可展开为代码模板。",
                    true,
                ),
                c(
                    "expand_key",
                    "展开按键",
                    "选择触发模板展开的按键。",
                    "Tab",
                    &["Tab", "Enter", "Space"],
                ),
                b(
                    "surround",
                    "启用环绕模板",
                    "选中代码后可套用环绕模板。",
                    true,
                ),
            ],
        )],
        "editor.file-types" => vec![sec(
            "文件类型",
            "配置文件扩展名与语法高亮的关联。",
            vec![
                t(
                    "extension",
                    "文件扩展名",
                    "以分号分隔，如 `rs;toml`。",
                    "rs",
                    "例如 rs;toml",
                    true,
                ),
                b(
                    "ignore_case",
                    "忽略大小写",
                    "扩展名匹配时不区分大小写。",
                    true,
                ),
                b(
                    "detect_by_content",
                    "按内容检测",
                    "根据文件头推断文件类型。",
                    true,
                ),
            ],
        )],
        "editor.copyright" => vec![sec(
            "版权",
            "配置源文件版权头模板。",
            vec![
                t(
                    "template",
                    "版权模板",
                    "新建文件时插入的版权声明。",
                    "",
                    "例如 Copyright 2026",
                    false,
                ),
                b(
                    "prompt_update",
                    "更新时提示",
                    "修改现有版权头前请求确认。",
                    true,
                ),
            ],
        )],
        "editor.inlay-hints.cpp" => vec![sec(
            "C/C++ 嵌入提示",
            "配置编辑器内联显示的形参与类型提示。",
            vec![
                b(
                    "parameter_hints",
                    "显示形参提示",
                    "调用处显示参数名提示。",
                    true,
                ),
                b(
                    "type_hints",
                    "显示类型提示",
                    "为 auto 等推断类型显示提示。",
                    true,
                ),
                i("max_length", "提示最大长度", "范围 5–120。", 30, 5, 120),
                i("padding", "提示水平间距", "范围 0–20。", 5, 0, 20),
            ],
        )],
        "editor.emmet" => vec![sec(
            "Emmet",
            "配置 Emmet 缩写展开。",
            vec![
                b(
                    "enabled",
                    "启用 Emmet",
                    "在支持的标记语言中展开缩写。",
                    true,
                ),
                b("html", "在 HTML 中启用", "仅在 HTML/XML 文件中启用。", true),
                t(
                    "filters",
                    "默认过滤器",
                    "例如 `html,css`。",
                    "html",
                    "html,css",
                    false,
                ),
            ],
        )],
        "editor.todo" => vec![sec(
            "TODO",
            "配置 TODO 注释的识别模式。",
            vec![
                b(
                    "enabled",
                    "启用 TODO 检查",
                    "在 TODO 工具窗中列出匹配注释。",
                    true,
                ),
                t(
                    "patterns",
                    "模式列表",
                    "以逗号分隔的关键字。",
                    "TODO,FIXME,XXX",
                    "TODO,FIXME",
                    true,
                ),
                b(
                    "current_file_only",
                    "仅当前文件",
                    "TODO 工具窗只显示当前编辑器中的项。",
                    false,
                ),
            ],
        )],
        "editor.textmate" => vec![sec(
            "TextMate 捆绑包",
            "配置 TextMate 语法与主题包。",
            vec![
                b(
                    "enabled",
                    "启用 TextMate 支持",
                    "加载 TextMate 语法与主题。",
                    true,
                ),
                p(
                    "bundle_path",
                    "捆绑包目录",
                    "留空使用内置目录。",
                    "",
                    "例如 D:\\textmate-bundles",
                    false,
                ),
            ],
        )],
        "editor.intentions" => vec![sec(
            "意图",
            "配置意图操作与快速修复提示。",
            vec![
                b(
                    "enabled",
                    "启用意图操作",
                    "允许 Alt+Enter 打开意图菜单。",
                    true,
                ),
                b(
                    "auto_show",
                    "自动显示意图",
                    "光标位于可修复位置时显示提示。",
                    true,
                ),
                i("delay_ms", "提示延迟（ms）", "范围 0–2000。", 300, 0, 2000),
            ],
        )],
        "editor.spelling" => vec![sec(
            "拼写检查",
            "配置自然语言拼写检查与词典。",
            vec![
                b(
                    "enabled",
                    "启用拼写检查",
                    "检查注释与字符串中的拼写。",
                    true,
                ),
                c(
                    "language",
                    "语言",
                    "选择拼写检查词典语言。",
                    "美国英语",
                    &["美国英语", "英国英语", "简体中文"],
                ),
                p(
                    "dictionary",
                    "自定义词典",
                    "每行一个单词的词典文件。",
                    "",
                    "例如 D:\\dict\\project.dic",
                    false,
                ),
                i(
                    "max_file_size_kb",
                    "最大文件大小（KB）",
                    "超过该大小的文件跳过检查，范围 10–10240。",
                    500,
                    10,
                    10240,
                ),
            ],
        )],
        "editor.grazi" => vec![sec(
            "语法和风格",
            "配置自然语言语法与风格检查。",
            vec![
                b(
                    "enabled",
                    "启用语法和风格检查",
                    "检查注释与文档中的语法问题。",
                    true,
                ),
                c(
                    "ruleset",
                    "规则集",
                    "选择检查严格程度。",
                    "默认",
                    &["默认", "严格", "宽松"],
                ),
                t(
                    "ignore_words",
                    "忽略词列表",
                    "以逗号分隔的单词。",
                    "",
                    "例如 keyide, gpui",
                    false,
                ),
            ],
        )],
        "editor.language-injection" => vec![sec(
            "语言注入",
            "配置字符串与模板中的嵌入式语言识别。",
            vec![
                b(
                    "enabled",
                    "启用语言注入",
                    "识别字符串中的 SQL/HTML/正则等语言。",
                    true,
                ),
                i("max_depth", "最大嵌套深度", "范围 1–10。", 3, 1, 10),
            ],
        )],
        "editor.duplicates" => vec![sec(
            "重复项",
            "配置重复代码片段检测。",
            vec![
                b("enabled", "检测重复项", "在编辑器中标记重复代码。", true),
                i("min_tokens", "最小 Token 数", "范围 10–500。", 40, 10, 500),
            ],
        )],
        "editor.reader-mode" => vec![sec(
            "阅读器模式",
            "配置只读阅读排版与字体。",
            vec![
                b(
                    "enabled",
                    "默认使用阅读器模式",
                    "打开文件时进入阅读排版。",
                    false,
                ),
                p(
                    "font",
                    "阅读字体",
                    "留空使用界面字体。",
                    "",
                    "例如 Georgia",
                    false,
                ),
                i("font_size", "阅读字号", "范围 10–32。", 16, 10, 32),
            ],
        )],

        // ---------------------------------------------------------- 版本控制
        "vcs.commit" => vec![sec(
            "提交",
            "配置提交前检查与消息处理。",
            vec![
                b(
                    "check_before_commit",
                    "提交前检查代码",
                    "提交前运行代码清理与检查。",
                    false,
                ),
                b(
                    "clear_message",
                    "提交后清空消息",
                    "提交成功后清空提交消息框。",
                    true,
                ),
                b(
                    "update_after_push",
                    "推送后更新项目",
                    "推送成功后自动执行更新。",
                    false,
                ),
            ],
        )],
        "vcs.shelf" => vec![sec(
            "搁置",
            "配置 Shelf/Stash 行为。",
            vec![
                b(
                    "auto_shelve",
                    "删除前自动搁置",
                    "删除或更新前自动保存更改到 Shelf。",
                    true,
                ),
                b(
                    "keep_permissions",
                    "保留文件权限",
                    "恢复搁置文件时保留权限位。",
                    true,
                ),
            ],
        )],
        "vcs.file-status-colors" => vec![sec(
            "文件状态颜色",
            "配置版本控制文件状态在工程视图中的颜色。",
            vec![
                t(
                    "modified",
                    "已修改",
                    "十六进制颜色值。",
                    "#4E9D6C",
                    "#4E9D6C",
                    true,
                ),
                t(
                    "added",
                    "已添加",
                    "十六进制颜色值。",
                    "#4E9D6C",
                    "#4E9D6C",
                    true,
                ),
                t(
                    "ignored",
                    "已忽略",
                    "十六进制颜色值。",
                    "#73767C",
                    "#73767C",
                    true,
                ),
            ],
        )],
        "vcs.log" => vec![sec(
            "日志",
            "配置版本控制日志视图。",
            vec![
                i("page_size", "每页提交数", "范围 10–1000。", 100, 10, 1000),
                b(
                    "show_timestamps",
                    "显示时间戳",
                    "在日志中显示提交时间。",
                    true,
                ),
                b(
                    "show_run_configs",
                    "显示运行配置变更",
                    "在日志中包含 .run 配置变更。",
                    true,
                ),
            ],
        )],
        "vcs.changelist" => vec![sec(
            "更改列表",
            "配置更改列表的激活与编辑规则。",
            vec![
                b(
                    "activate_on_focus",
                    "移动焦点时激活",
                    "光标进入文件时激活对应更改列表。",
                    true,
                ),
                b(
                    "allow_edit_inactive",
                    "允许编辑非活动列表",
                    "可直接修改非活动更改列表中的文件。",
                    false,
                ),
            ],
        )],
        "vcs.mapping" => vec![sec(
            "目录映射",
            "配置 VCS 根目录与本地路径映射。",
            vec![
                t(
                    "mappings",
                    "映射列表",
                    "每行 `远程=本地`。",
                    "",
                    "例如 /trunk=.",
                    false,
                ),
                b(
                    "auto_detect",
                    "自动检测映射",
                    "根据工作副本推断映射关系。",
                    true,
                ),
            ],
        )],
        "vcs.confirmation" => vec![sec(
            "确认",
            "配置破坏性版本控制操作前的确认。",
            vec![
                b("delete", "删除前确认", "删除版本控制文件前请求确认。", true),
                b(
                    "force_update",
                    "强制更新前确认",
                    "强制更新覆盖本地更改前请求确认。",
                    true,
                ),
                b("move", "移动前确认", "跨 VCS 移动文件前请求确认。", false),
            ],
        )],
        "vcs.issue-navigation" => vec![sec(
            "问题导航",
            "配置提交消息中问题编号的识别与跳转。",
            vec![
                b(
                    "enabled",
                    "启用问题导航",
                    "将提交消息中的问题编号转为链接。",
                    true,
                ),
                t(
                    "pattern",
                    "问题模式",
                    "匹配问题编号的正则表达式。",
                    "[A-Z]+-\\d+",
                    "例如 [A-Z]+-\\d+",
                    true,
                ),
            ],
        )],
        "vcs.git" => vec![sec(
            "Git",
            "配置 Git 可执行文件与常用行为。",
            vec![
                p(
                    "executable",
                    "Git 可执行文件",
                    "留空使用 PATH 中的 git。",
                    "",
                    "例如 C:\\Program Files\\Git\\cmd\\git.exe",
                    false,
                ),
                b(
                    "update_before_push",
                    "推送前更新",
                    "推送前先拉取远程更改。",
                    false,
                ),
                b("push_tags", "推送标签", "推送分支时同时推送标签。", false),
            ],
        )],
        "vcs.github" => vec![sec(
            "GitHub",
            "配置 GitHub 帐户与同步行为。",
            vec![
                t(
                    "accounts",
                    "管理帐户",
                    "以逗号分隔的 GitHub 帐户。",
                    "",
                    "例如 octocat",
                    false,
                ),
                b("sync_fork", "同步 fork", "在拉取请求前同步上游分支。", true),
                c(
                    "auth",
                    "身份验证",
                    "选择 GitHub 认证方式。",
                    "GitHub CLI",
                    &["GitHub CLI", "令牌", "SSH"],
                ),
            ],
        )],
        "vcs.gitlab" => vec![sec(
            "GitLab",
            "配置 GitLab 服务器与默认项目设置。",
            vec![
                t(
                    "url",
                    "GitLab 服务器 URL",
                    "GitLab 实例地址。",
                    "https://gitlab.com",
                    "https://gitlab.com",
                    true,
                ),
                t(
                    "remote",
                    "默认远程名称",
                    "合并请求使用的远程名。",
                    "origin",
                    "origin",
                    true,
                ),
                c(
                    "auth",
                    "身份验证",
                    "选择 GitLab 认证方式。",
                    "令牌",
                    &["令牌", "OAuth", "SSH"],
                ),
            ],
        )],

        // ---------------------------------------------------------- 构建/执行/调试
        "build.coverage" => vec![sec(
            "覆盖率",
            "配置测试覆盖率收集与报告。",
            vec![
                b("enabled", "启用覆盖率", "运行测试时收集覆盖率数据。", false),
                p(
                    "report_dir",
                    "报告目录",
                    "覆盖率报告输出目录。",
                    "target/coverage",
                    "target/coverage",
                    false,
                ),
                b(
                    "include_tests",
                    "包含测试代码",
                    "在报告中包含测试文件。",
                    true,
                ),
            ],
        )],
        "build.debugger.dap" => vec![sec(
            "DAP 调试器",
            "配置 Debug Adapter Protocol 适配器。",
            vec![
                p(
                    "adapter",
                    "适配器可执行文件",
                    "DAP 适配器命令。",
                    "",
                    "例如 lldb-dap",
                    false,
                ),
                t(
                    "args",
                    "启动参数",
                    "以空格分隔的适配器参数。",
                    "",
                    "--port 4711",
                    false,
                ),
                i(
                    "timeout_seconds",
                    "启动超时（秒）",
                    "范围 1–120。",
                    15,
                    1,
                    120,
                ),
                c(
                    "log_level",
                    "日志级别",
                    "适配器日志详细程度。",
                    "信息",
                    LOG_LEVELS,
                ),
            ],
        )],
        "build.debugger.server" => vec![sec(
            "调试服务器",
            "配置调试服务器监听地址与端口。",
            vec![
                t(
                    "host",
                    "监听地址",
                    "调试服务器绑定地址。",
                    "127.0.0.1",
                    "127.0.0.1",
                    true,
                ),
                i("port", "监听端口", "范围 1024–65535。", 4711, 1024, 65535),
                b(
                    "auto_start",
                    "调试前自动启动",
                    "启动调试会话时自动启动服务器。",
                    true,
                ),
            ],
        )],
        "build.debugger.profiles" => vec![sec(
            "调试配置文件",
            "配置调试器配置集合的默认路径。",
            vec![
                t(
                    "profile",
                    "默认配置",
                    "默认使用的调试配置名称。",
                    "default",
                    "default",
                    true,
                ),
                p(
                    "search_path",
                    "配置文件搜索路径",
                    "留空使用工程根目录。",
                    "",
                    "例如 .idea/debug-profiles",
                    false,
                ),
            ],
        )],
        "build.run-targets" => vec![sec(
            "运行目标",
            "配置可执行构建目标的运行方式。",
            vec![
                t(
                    "default_target",
                    "默认运行目标",
                    "运行按钮使用的目标名。",
                    "",
                    "例如 keyide",
                    false,
                ),
                p(
                    "workdir",
                    "工作目录",
                    "留空使用构建输出目录。",
                    "",
                    "例如 target/debug",
                    false,
                ),
                b(
                    "build_before_run",
                    "运行前构建",
                    "启动前自动构建所选目标。",
                    true,
                ),
            ],
        )],

        // ---------------------------------------------------------- 语言与框架
        "language.markdown" => vec![sec(
            "Markdown",
            "配置 Markdown 预览与格式。",
            vec![
                b(
                    "preview",
                    "启用实时预览",
                    "在编辑器中并排显示渲染预览。",
                    true,
                ),
                c(
                    "line_breaks",
                    "换行方式",
                    "选择软换行处理方式。",
                    "遵循 CommonMark",
                    &["遵循 CommonMark", "始终换行"],
                ),
                b("format_tables", "格式化表格", "保存时对齐表格列。", false),
            ],
        )],
        "language.mermaid" => vec![sec(
            "Mermaid",
            "配置 Mermaid 图表预览。",
            vec![
                b(
                    "enabled",
                    "启用图表预览",
                    "渲染 Markdown 中的 Mermaid 代码块。",
                    true,
                ),
                c(
                    "theme",
                    "图表主题",
                    "选择图表配色主题。",
                    "跟随 IDE",
                    &["跟随 IDE", "暗色", "亮色", "中性"],
                ),
                i(
                    "max_width",
                    "最大宽度（px）",
                    "范围 200–2000。",
                    800,
                    200,
                    2000,
                ),
            ],
        )],
        "language.json-schema" => vec![sec(
            "JSON 架构",
            "配置 JSON Schema 验证与版本。",
            vec![
                c(
                    "version",
                    "默认架构版本",
                    "选择缺省 JSON Schema 草案。",
                    "Draft 7",
                    &["Draft 7", "Draft 2019-09", "Draft 2020-12"],
                ),
                b(
                    "validate",
                    "自动验证",
                    "编辑时根据 $schema 验证 JSON。",
                    true,
                ),
            ],
        )],
        "language.json-schema.remote" => vec![sec(
            "远程 JSON 架构",
            "配置远程架构目录与缓存。",
            vec![
                t(
                    "catalog_url",
                    "架构目录 URL",
                    "远程 schema 目录地址。",
                    "https://www.schemastore.org/api/json/catalog.json",
                    "https://...",
                    false,
                ),
                b(
                    "auto_download",
                    "自动下载架构",
                    "打开 JSON 文件时按需下载。",
                    true,
                ),
                i(
                    "cache_hours",
                    "缓存时间（小时）",
                    "范围 1–720。",
                    24,
                    1,
                    720,
                ),
            ],
        )],

        // ---------------------------------------------------------- MCP 服务器 / Air

        // ---------------------------------------------------------- 工具
        "tools.trusted-domains" => tool_domains(),
        "tools.screen-forwarding" => vec![sec(
            "屏幕转发",
            "配置远程开发时转发的屏幕与显示。",
            vec![
                b(
                    "enabled",
                    "启用屏幕转发",
                    "允许远程会话查看本地屏幕。",
                    false,
                ),
                c(
                    "quality",
                    "画质",
                    "选择转发画质。",
                    "自动",
                    &["流畅", "自动", "高清"],
                ),
            ],
        )],
        "tools.ssh-agent-forwarding" => vec![sec(
            "SSH 代理转发",
            "配置 SSH 连接中的代理转发策略。",
            vec![
                b(
                    "enabled",
                    "启用代理转发",
                    "将本地 SSH 代理转发到远程主机。",
                    true,
                ),
                b("strict", "严格模式", "仅转发受信任主机的代理。", false),
            ],
        )],
        "tools.csv-formats" => vec![sec(
            "CSV 格式",
            "配置 CSV 文件的默认格式。",
            vec![
                c(
                    "delimiter",
                    "分隔符",
                    "选择默认字段分隔符。",
                    "自动检测",
                    &["自动检测", "逗号", "分号", "制表符", "竖线"],
                ),
                b("header", "首行作为表头", "将第一行视为列名。", true),
                t(
                    "encoding",
                    "默认编码",
                    "CSV 文件编码。",
                    "UTF-8",
                    "UTF-8",
                    true,
                ),
            ],
        )],
        "tools.features-trainer" => vec![sec(
            "Features Trainer",
            "配置功能学习提示与练习。",
            vec![
                b("enabled", "启用学习提示", "在编辑器中显示功能提示。", true),
                b(
                    "show_on_startup",
                    "启动时显示每日提示",
                    "启动 IDE 时展示一条提示。",
                    false,
                ),
            ],
        )],
        "tools.http-client" => vec![sec(
            "HTTP 客户端",
            "配置 HTTP 请求文件与响应处理。",
            vec![
                i(
                    "timeout_seconds",
                    "请求超时（秒）",
                    "范围 1–600。",
                    60,
                    1,
                    600,
                ),
                b(
                    "follow_redirects",
                    "跟随重定向",
                    "自动跟随 3xx 响应。",
                    true,
                ),
                b(
                    "save_cookies",
                    "保存 Cookie",
                    "在会话间保留响应 Cookie。",
                    false,
                ),
                p(
                    "environment",
                    "环境文件",
                    "留空使用工程根目录 http-client.env.json。",
                    "",
                    "http-client.env.json",
                    false,
                ),
            ],
        )],
        "tools.rsync" => vec![sec(
            "Rsync",
            "配置 Rsync 部署与同步。",
            vec![
                p(
                    "executable",
                    "Rsync 可执行文件",
                    "留空使用 PATH 中的 rsync。",
                    "rsync",
                    "rsync",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "附加 rsync 参数。",
                    "-avz",
                    "-avz --delete",
                    false,
                ),
                b("dry_run", "默认空运行", "仅预览同步而不实际写入。", false),
            ],
        )],
        "tools.ssh-console" => vec![sec(
            "SSH 终端",
            "配置内置 SSH 终端会话。",
            vec![
                i(
                    "scrollback_lines",
                    "回滚行数",
                    "范围 100–100000。",
                    2000,
                    100,
                    100000,
                ),
                b(
                    "copy_on_select",
                    "选中即复制",
                    "鼠标选中文本时自动复制。",
                    false,
                ),
                t("encoding", "编码", "终端字符编码。", "UTF-8", "UTF-8", true),
            ],
        )],
        "tools.ssh-config" => vec![sec(
            "SSH 配置",
            "配置 SSH 连接与配置文件位置。",
            vec![
                p(
                    "config_file",
                    "配置文件",
                    "留空使用 ~/.ssh/config。",
                    "",
                    "~/.ssh/config",
                    false,
                ),
                b(
                    "parse_config",
                    "解析 ~/.ssh/config",
                    "从 SSH 配置读取主机列表。",
                    true,
                ),
                i(
                    "connect_timeout",
                    "连接超时（秒）",
                    "范围 1–120。",
                    15,
                    1,
                    120,
                ),
            ],
        )],
        "tools.web-browsers" => vec![sec(
            "Web 浏览器和预览",
            "配置内置预览浏览器。",
            vec![
                b("enabled", "启用内置预览", "在 IDE 中打开 HTML 预览。", true),
                c(
                    "browser",
                    "默认浏览器",
                    "选择预览使用的浏览器。",
                    "内置",
                    &["内置", "系统默认", "自定义"],
                ),
                b(
                    "reload_on_save",
                    "保存时刷新",
                    "保存 HTML/CSS 时自动刷新预览。",
                    true,
                ),
            ],
        )],
        "tools.xpath" => vec![sec(
            "XPath 查看器",
            "配置 XPath 表达式求值。",
            vec![
                b(
                    "enabled",
                    "启用 XPath 查看器",
                    "在工具窗中求值 XPath。",
                    true,
                ),
                b(
                    "namespace_aware",
                    "启用命名空间",
                    "按文档命名空间解析表达式。",
                    true,
                ),
            ],
        )],
        "tools.actions-on-save" => vec![sec(
            "保存时的操作",
            "配置保存文件时自动执行的动作。",
            vec![
                b(
                    "optimize_imports",
                    "优化 import",
                    "保存时自动整理 import。",
                    false,
                ),
                b("reformat", "重新格式化", "保存时按代码样式格式化。", false),
                b(
                    "run_actions",
                    "运行已配置动作",
                    "执行下方列出的保存时动作。",
                    false,
                ),
                t(
                    "actions",
                    "动作列表",
                    "以逗号分隔的动作 id。",
                    "",
                    "例如 OptimizeImports, ReformatCode",
                    false,
                ),
            ],
        )],
        "tools.feature-suggester" => vec![sec(
            "功能建议器",
            "配置基于当前操作的功能提示。",
            vec![
                b("enabled", "启用功能建议", "在提示中推荐相关功能。", true),
                i("max_suggestions", "最大建议数", "范围 1–10。", 3, 1, 10),
            ],
        )],
        "tools.startup-tasks" => vec![sec(
            "启动任务",
            "配置 IDE 启动后自动执行的任务。",
            vec![
                b(
                    "enabled",
                    "启用启动任务",
                    "启动时运行下方列出的任务。",
                    false,
                ),
                t(
                    "tasks",
                    "任务列表",
                    "以逗号分隔的任务名，如 OpenLastProject。",
                    "OpenLastProject",
                    "OpenLastProject",
                    false,
                ),
            ],
        )],
        "tools.diagrams" => vec![sec(
            "图表",
            "配置类图与架构图渲染。",
            vec![
                b(
                    "enabled",
                    "启用图表",
                    "在编辑器中渲染 Mermaid/PlantUML 图表。",
                    true,
                ),
                c(
                    "layout",
                    "布局方向",
                    "选择默认图表布局方向。",
                    "自动",
                    &["自动", "从上到下", "从左到右"],
                ),
            ],
        )],
        "tools.external-tools" => vec![sec(
            "外部工具",
            "配置从 IDE 调用的外部命令。",
            vec![
                b(
                    "enabled",
                    "启用外部工具",
                    "在工具菜单中显示外部工具。",
                    true,
                ),
                c(
                    "output",
                    "输出位置",
                    "选择外部工具输出显示方式。",
                    "工具窗",
                    &["工具窗", "终端", "不显示"],
                ),
            ],
        )],
        "tools.diff-merge" => vec![sec(
            "差异与合并",
            "配置差异查看器与合并工具。",
            vec![
                b(
                    "ignore_whitespace",
                    "忽略空白差异",
                    "比较时忽略空白字符变化。",
                    false,
                ),
                c(
                    "view",
                    "默认视图",
                    "选择差异显示布局。",
                    "并排",
                    &["并排", "统一"],
                ),
                i("context_lines", "上下文行数", "范围 0–50。", 3, 0, 50),
            ],
        )],
        "tools.terminal" => vec![sec(
            "终端",
            "配置内置终端的外观与行为。",
            vec![
                p(
                    "shell",
                    "Shell 路径",
                    "留空使用系统默认 Shell。",
                    "",
                    "例如 pwsh.exe",
                    false,
                ),
                i(
                    "scrollback_lines",
                    "回滚行数",
                    "范围 100–100000。",
                    2000,
                    100,
                    100000,
                ),
                b(
                    "copy_on_select",
                    "选中即复制",
                    "鼠标选中文本时自动复制。",
                    false,
                ),
                c(
                    "cursor_shape",
                    "光标形状",
                    "选择终端光标样式。",
                    "块",
                    &["块", "下划线", "竖线"],
                ),
            ],
        )],
        "tools.remote-external-tools" => vec![sec(
            "远程 SSH 外部工具",
            "配置在远程主机上执行的外部工具。",
            vec![
                b(
                    "enabled",
                    "启用远程外部工具",
                    "允许远程 SSH 会话调用工具。",
                    true,
                ),
                p(
                    "ssh_config",
                    "SSH 配置",
                    "留空使用 ~/.ssh/config。",
                    "",
                    "~/.ssh/config",
                    false,
                ),
            ],
        )],

        // ---------------------------------------------------------- 数据库

        // ---------------------------------------------------------- 备份同步
        "backup-sync" => vec![sec(
            "Backup and Sync",
            "配置设置备份与跨设备同步（未启用时全部选项仅保存在本机）。",
            vec![
                b(
                    "enabled",
                    "启用备份与同步",
                    "将 IDE 设置备份到所选位置。",
                    false,
                ),
                b(
                    "include_settings",
                    "包含 IDE 设置",
                    "同步外观、键位与编辑器选项。",
                    true,
                ),
                b(
                    "include_plugins",
                    "包含插件列表",
                    "同步已启用插件清单。",
                    false,
                ),
                i(
                    "interval_minutes",
                    "同步间隔（分钟）",
                    "范围 5–1440。",
                    60,
                    5,
                    1440,
                ),
                p(
                    "directory",
                    "本地备份目录",
                    "留空使用默认配置目录。",
                    "",
                    "例如 D:\\keyide-backup",
                    false,
                ),
            ],
        )],

        // ------------------------------------------------ R3-02 补齐的 Community 页面
        "language.java.jvm-logging" => vec![sec(
            "JVM 日志记录",
            "配置 JVM 日志输出与调试日志。",
            vec![
                b(
                    "enabled",
                    "启用 JVM 日志记录",
                    "记录 JVM 运行时诊断日志。",
                    false,
                ),
                c(
                    "level",
                    "日志级别",
                    "选择日志详细程度。",
                    "警告",
                    &["错误", "警告", "信息", "调试"],
                ),
                t(
                    "log_file",
                    "日志文件",
                    "留空使用默认临时目录。",
                    "",
                    "jvm.log",
                    false,
                ),
            ],
        )],
        "language.kotlin.scripting" => vec![sec(
            "Kotlin 脚本",
            "配置 Kotlin 脚本编译与运行。",
            vec![
                b(
                    "enabled",
                    "启用脚本支持",
                    "允许运行 Kotlin 脚本文件。",
                    true,
                ),
                i("timeout_seconds", "超时（秒）", "范围 1–600。", 30, 1, 600),
                t(
                    "script_params",
                    "脚本参数",
                    "传递给脚本的额外参数。",
                    "",
                    "-Dkey=value",
                    false,
                ),
            ],
        )],
        "language.groovy" => vec![sec(
            "Groovy",
            "配置 Groovy 语言与脚本选项。",
            vec![
                b(
                    "enabled",
                    "启用 Groovy 支持",
                    "启用 Groovy 语法与编辑辅助。",
                    true,
                ),
                c(
                    "grade_level",
                    "语言级别",
                    "选择 Groovy 语法级别。",
                    "自动",
                    &["自动", "Groovy 2", "Groovy 3", "Groovy 4"],
                ),
                b(
                    "script_support",
                    "支持脚本文件",
                    "识别 .groovy 脚本。",
                    true,
                ),
            ],
        )],
        "language.html" => vec![sec(
            "HTML",
            "配置 HTML 编辑与预览。",
            vec![
                b(
                    "enabled",
                    "启用 HTML 支持",
                    "启用 HTML 标签补全与高亮。",
                    true,
                ),
                c(
                    "default_extension",
                    "默认扩展名",
                    "新建 HTML 文件使用的扩展名。",
                    "html",
                    &["html", "htm", "xhtml"],
                ),
                b(
                    "tag_completion",
                    "自动闭合标签",
                    "输入开始标签时补全结束标签。",
                    true,
                ),
            ],
        )],
        "language.xml" => vec![sec(
            "XML",
            "配置 XML 编辑与格式化。",
            vec![
                b(
                    "enabled",
                    "启用 XML 支持",
                    "启用 XML 架构校验与格式化。",
                    true,
                ),
                i("wrap_column", "格式化换行列", "范围 40–400。", 120, 40, 400),
                b(
                    "tag_completion",
                    "自动闭合标签",
                    "输入开始标签时补全结束标签。",
                    true,
                ),
            ],
        )],
        "language.json" => vec![sec(
            "JSON",
            "配置 JSON 编辑与架构校验。",
            vec![
                b("enabled", "启用 JSON 支持", "启用 JSON 语法检查。", true),
                b(
                    "schema_validation",
                    "启用架构校验",
                    "按 JSON 架构验证文件。",
                    true,
                ),
                c(
                    "trailing_comma",
                    "尾随逗号",
                    "允许 JSON5 风格尾随逗号。",
                    "禁止",
                    &["禁止", "允许"],
                ),
            ],
        )],
        "language.yaml" => vec![sec(
            "YAML",
            "配置 YAML 编辑与校验。",
            vec![
                b(
                    "enabled",
                    "启用 YAML 支持",
                    "启用 YAML 语法检查与补全。",
                    true,
                ),
                c(
                    "schema_source",
                    "架构来源",
                    "选择 YAML 架构获取方式。",
                    "自动",
                    &["自动", "内置", "禁用"],
                ),
                b("duplicate_keys", "检测重复键", "报告重复的映射键。", true),
            ],
        )],
        "language.toml" => vec![sec(
            "TOML",
            "配置 TOML 编辑与校验。",
            vec![
                b(
                    "enabled",
                    "启用 TOML 支持",
                    "启用 TOML 语法高亮与补全。",
                    true,
                ),
                b(
                    "schema_validation",
                    "校验表结构",
                    "检查表与键定义冲突。",
                    true,
                ),
                c(
                    "line_ending",
                    "换行符",
                    "TOML 文件默认换行符。",
                    "LF",
                    &["LF", "CRLF"],
                ),
            ],
        )],
        "language.xml.catalog" => vec![sec(
            "XML 目录",
            "配置 XML Catalog 条目与映射。",
            vec![
                b(
                    "use_catalog",
                    "使用 XML 目录",
                    "解析 XML 时参考目录映射。",
                    true,
                ),
                p(
                    "catalog_path",
                    "目录文件路径",
                    "本地 XML Catalog 路径。",
                    "",
                    "catalog.xml",
                    false,
                ),
                b(
                    "prefer_public_id",
                    "优先 Public ID",
                    "匹配时优先使用 Public ID。",
                    false,
                ),
            ],
        )],
        "language.default-xml-schemas" => vec![sec(
            "默认 XML 架构",
            "配置默认 XML 架构映射（按命名空间/URI）。",
            vec![
                b("enabled", "启用默认架构", "加载内置默认 XML 架构。", true),
                t(
                    "schema_mapping",
                    "架构映射",
                    "命名空间到架构路径的映射。",
                    "",
                    "namespace=path",
                    false,
                ),
                b(
                    "auto_detect",
                    "自动检测架构",
                    "打开 XML 时自动匹配架构。",
                    true,
                ),
            ],
        )],
        "build.maven.importing" => vec![sec(
            "Maven 导入",
            "配置 Maven 项目导入与依赖解析。",
            vec![
                b(
                    "auto_import",
                    "自动导入 Maven 项目",
                    "检测到 pom.xml 变更时自动同步。",
                    false,
                ),
                b(
                    "import_after_create",
                    "新建项目后导入",
                    "创建项目后立即执行 Maven 导入。",
                    true,
                ),
                c(
                    "jdk_for_import",
                    "导入使用的 JDK",
                    "选择导入运行环境。",
                    "项目 JDK",
                    &["项目 JDK", "内置 JDK", "指定 JDK"],
                ),
                i(
                    "vm_options_mb",
                    "导入堆内存（MB）",
                    "范围 128–8192。",
                    1024,
                    128,
                    8192,
                ),
            ],
        )],
        "build.maven.ignored-files" => vec![sec(
            "已忽略的文件",
            "管理 Maven 导入忽略的文件模式。",
            vec![
                b(
                    "use_ignore_list",
                    "启用忽略列表",
                    "导入时跳过匹配的文件。",
                    true,
                ),
                t(
                    "patterns",
                    "忽略模式",
                    "以分号分隔的 glob 模式。",
                    "**/target/**",
                    "**/build/**",
                    false,
                ),
                b(
                    "exclude_from_index",
                    "从索引排除",
                    "忽略文件不进入搜索索引。",
                    false,
                ),
            ],
        )],
        "build.maven.runner" => vec![sec(
            "Maven 运行程序",
            "配置 Maven 运行参数与环境。",
            vec![
                c(
                    "jre",
                    "Maven JRE",
                    "选择运行 Maven 的 JRE。",
                    "项目 JRE",
                    &["项目 JRE", "内置 JRE", "指定 JRE"],
                ),
                t(
                    "vm_options",
                    "VM 选项",
                    "传递给 Maven JVM 的选项。",
                    "",
                    "-Xmx1024m",
                    false,
                ),
                b(
                    "skip_tests",
                    "默认跳过测试",
                    "运行目标时传递 -DskipTests。",
                    false,
                ),
                i("threads", "并行线程数", "范围 1–64。", 1, 1, 64),
            ],
        )],
        "build.maven.test-running" => vec![sec(
            "运行测试",
            "配置 Maven 测试运行行为。",
            vec![
                b(
                    "run_tests",
                    "运行测试",
                    "在测试运行中启用 Maven 测试。",
                    true,
                ),
                t(
                    "test_args",
                    "测试参数",
                    "额外测试参数。",
                    "",
                    "-Dtest=ExampleTest",
                    false,
                ),
                b(
                    "keep_running",
                    "保持运行",
                    "测试失败后继续运行其它测试。",
                    false,
                ),
            ],
        )],
        "build.gradle.xdl" => vec![sec(
            "XDL",
            "配置 Gradle XDL 声明式语言支持。",
            vec![
                b(
                    "enabled",
                    "启用 XDL 支持",
                    "启用 Gradle XDL 文件编辑。",
                    true,
                ),
                b("schema_validation", "架构校验", "校验 XDL 文档结构。", true),
                c(
                    "version",
                    "XDL 版本",
                    "选择目标 XDL 版本。",
                    "自动",
                    &["自动", "1.0", "2.0"],
                ),
            ],
        )],
        "build.compiler.java" => vec![sec(
            "Java 编译器",
            "配置 Java 编译选项。",
            vec![
                b(
                    "use_project_jdk",
                    "使用项目 JDK 编译",
                    "使用项目配置的 JDK。",
                    true,
                ),
                t(
                    "additional_params",
                    "附加命令行参数",
                    "传递给 javac 的额外参数。",
                    "",
                    "-parameters",
                    false,
                ),
                b(
                    "generate_debug_info",
                    "生成调试信息",
                    "在字节码中包含调试信息。",
                    true,
                ),
                c(
                    "target_bytecode",
                    "目标字节码版本",
                    "选择输出 class 版本。",
                    "跟随项目",
                    &["跟随项目", "8", "11", "17", "21"],
                ),
            ],
        )],
        "build.compiler.excludes" => vec![sec(
            "排除",
            "配置不参与编译的文件模式。",
            vec![
                b("enabled", "启用排除列表", "编译时排除匹配文件。", true),
                t(
                    "exclude_patterns",
                    "排除模式",
                    "以分号分隔的 glob。",
                    "**/generated/**",
                    "**/tmp/**",
                    false,
                ),
                b(
                    "exclude_build_dir",
                    "排除输出目录",
                    "自动排除构建输出目录。",
                    true,
                ),
            ],
        )],
        "build.compiler.annotation-processors" => vec![sec(
            "注解处理器",
            "配置注解处理器发现与参数。",
            vec![
                b(
                    "enable_annotation_processing",
                    "启用注解处理",
                    "编译期间运行注解处理器。",
                    true,
                ),
                b(
                    "obtain_processors_from_classpath",
                    "从类路径获取处理器",
                    "扫描编译类路径中的处理器。",
                    true,
                ),
                t(
                    "processor_path",
                    "处理器路径",
                    "显式指定处理器类路径。",
                    "",
                    "lib/processor.jar",
                    false,
                ),
                t(
                    "processor_args",
                    "处理器参数",
                    "传递给处理器的 -A 选项。",
                    "",
                    "key=value",
                    false,
                ),
            ],
        )],
        "build.compiler.validation" => vec![sec(
            "验证",
            "配置重新编译前的字节码/类文件验证。",
            vec![
                b(
                    "validate_on_build",
                    "构建时验证",
                    "在构建前检查无效类文件。",
                    true,
                ),
                b(
                    "check_cyclic_dependencies",
                    "检查循环依赖",
                    "报告模块间循环依赖。",
                    false,
                ),
                i("max_errors", "最大错误数", "范围 1–1000。", 100, 1, 1000),
            ],
        )],
        "build.compiler.rmi" => vec![sec(
            "RMI 编译器",
            "配置 JRMP 存根与骨架生成。",
            vec![
                b("enabled", "启用 RMI 编译", "为远程接口生成存根。", false),
                i("port", "生成端口", "范围 1–65535。", 0, 0, 65535),
                c(
                    "protocol",
                    "协议",
                    "选择 RMI 协议版本。",
                    "JRMP",
                    &["JRMP", "IIOP"],
                ),
            ],
        )],
        "build.compiler.kotlin" => vec![sec(
            "Kotlin 编译器",
            "配置 Kotlin 编译选项。",
            vec![
                b(
                    "use_project_jdk",
                    "使用项目 JDK",
                    "使用项目配置的 JDK 运行编译器。",
                    true,
                ),
                t(
                    "additional_params",
                    "附加参数",
                    "传递给 kotlinc 的额外参数。",
                    "",
                    "-Xjsr305=strict",
                    false,
                ),
                c(
                    "language_version",
                    "语言版本",
                    "选择 Kotlin 语言版本。",
                    "跟随项目",
                    &["跟随项目", "1.9", "2.0", "2.1"],
                ),
                b(
                    "generate_debug_info",
                    "生成调试信息",
                    "包含行号与源文件信息。",
                    true,
                ),
            ],
        )],
        "build.remote-jar-repositories" => vec![sec(
            "远程 Jar 仓库",
            "配置远程 Maven 仓库与认证。",
            vec![
                t(
                    "repository_url",
                    "仓库地址",
                    "远程仓库 URL。",
                    "",
                    "https://repo.example.com",
                    false,
                ),
                c(
                    "auth_type",
                    "认证方式",
                    "选择仓库认证方式。",
                    "无",
                    &["无", "用户名/密码", "令牌"],
                ),
                b("use_mirrors", "使用镜像", "按镜像配置重定向请求。", false),
            ],
        )],
        "editor.general.tabs.appearance" => vec![sec(
            "标签页外观",
            "配置编辑器标签页显示行数与外观。",
            vec![
                b("show_tabs", "显示标签页", "在编辑器中显示标签页。", true),
                c(
                    "tab_placement",
                    "标签页位置",
                    "选择标签页排列位置。",
                    "顶部",
                    &["顶部", "底部", "左侧", "右侧"],
                ),
                i("max_rows", "最大显示行数", "范围 1–5。", 1, 1, 5),
                b(
                    "show_close_button",
                    "显示关闭按钮",
                    "在标签页上显示关闭按钮。",
                    true,
                ),
            ],
        )],
        "editor.general.tabs.closing" => vec![sec(
            "关闭策略",
            "配置标签页关闭行为。",
            vec![
                b(
                    "close_last_with_project",
                    "关闭项目时关闭全部标签",
                    "关闭项目时一并关闭标签页。",
                    true,
                ),
                c(
                    "close_behavior",
                    "关闭未修改标签",
                    "未修改标签的关闭时机。",
                    "立即",
                    &["立即", "询问", "保留"],
                ),
                b(
                    "confirm_close",
                    "关闭前确认",
                    "有未保存修改时提示确认。",
                    true,
                ),
            ],
        )],
        "editor.general.tabs.management" => vec![sec(
            "标签页管理",
            "配置标签页打开与复用策略。",
            vec![
                b(
                    "reuse_preview_tab",
                    "复用预览标签",
                    "单击打开文件时复用同一预览标签。",
                    true,
                ),
                i(
                    "tab_limit",
                    "标签页上限",
                    "范围 1–100；超过后自动关闭最旧标签。",
                    10,
                    1,
                    100,
                ),
                b(
                    "activate_on_open",
                    "打开时激活",
                    "打开文件后立即切换到该标签。",
                    true,
                ),
            ],
        )],
        "editor.code.smart-keys" => vec![sec(
            "智能键",
            "配置自动配对与上下文感知编辑。",
            vec![
                b(
                    "auto_insert_pair",
                    "自动插入成对括号",
                    "输入左括号时自动补全右括号。",
                    true,
                ),
                b(
                    "surround_selection",
                    "包围选区",
                    "输入括号时包围已选文本。",
                    true,
                ),
                b("smart_backspace", "智能退格", "删除空配对括号。", true),
                b("auto_indent", "自动缩进", "回车时保持缩进。", true),
            ],
        )],
        "editor.code.completion" => vec![sec(
            "代码补全",
            "配置补全建议与弹出行为。",
            vec![
                b(
                    "show_suggestions",
                    "自动弹出补全",
                    "输入时自动显示补全建议。",
                    true,
                ),
                b(
                    "case_sensitive",
                    "区分大小写",
                    "补全匹配区分大小写。",
                    false,
                ),
                i("delay_ms", "弹出延迟（ms）", "范围 0–1000。", 100, 0, 1000),
                b(
                    "insert_single_choice",
                    "单一候选自动插入",
                    "仅一个候选时按 Enter 自动插入。",
                    false,
                ),
            ],
        )],
        "editor.code.mouse" => vec![sec(
            "鼠标控制",
            "配置鼠标滚轮与编辑交互。",
            vec![
                b(
                    "change_font_size_with_wheel",
                    "Ctrl+滚轮更改字体大小",
                    "按住 Ctrl 滚动滚轮缩放字号。",
                    true,
                ),
                b(
                    "wheel_scrolls_tabs",
                    "滚轮切换标签页",
                    "用滚轮在标签页之间切换。",
                    false,
                ),
                b(
                    "drag_and_drop",
                    "启用拖放编辑",
                    "允许拖放文本移动选中内容。",
                    true,
                ),
            ],
        )],
        "editor.code.virtual-space" => vec![sec(
            "虚拟空间",
            "配置光标可越过的虚拟空白。",
            vec![
                b(
                    "allow_after_line_end",
                    "允许光标在行尾后定位",
                    "可在行尾之后放置光标。",
                    true,
                ),
                b(
                    "show_at_file_bottom",
                    "文件底部显示虚拟空间",
                    "允许在文件末尾下方定位。",
                    true,
                ),
                i("bottom_lines", "底部虚拟行数", "范围 0–100。", 3, 0, 100),
            ],
        )],
        "editor.code.soft-wraps" => vec![sec(
            "自动换行",
            "配置编辑器自动换行。",
            vec![
                b(
                    "use_soft_wraps",
                    "编辑器中使用自动换行",
                    "长行在视口宽度处折行。",
                    false,
                ),
                t(
                    "soft_wrap_files",
                    "自动换行文件",
                    "匹配的文件自动启用换行。",
                    "",
                    "*.md;*.txt",
                    false,
                ),
                b(
                    "wrap_at_whitespace",
                    "按空白换行",
                    "优先在空白处折行。",
                    true,
                ),
                b(
                    "show_wrap_marker",
                    "显示换行标记",
                    "在折行处显示箭头标记。",
                    true,
                ),
            ],
        )],
        "editor.code.scrolling" => vec![sec(
            "滚动",
            "配置编辑器滚动行为。",
            vec![
                b("smooth_scrolling", "平滑滚动", "启用滚动动画。", false),
                i("vertical_offset", "垂直偏移行数", "范围 0–50。", 0, 0, 50),
                b(
                    "keep_caret_centered",
                    "保持光标居中",
                    "滚动时尽量保持光标垂直居中。",
                    false,
                ),
            ],
        )],
        "editor.code.folding" => vec![sec(
            "折叠",
            "配置代码折叠行为。",
            vec![
                b("enable_folding", "启用代码折叠", "显示可折叠区块。", true),
                b("fold_imports", "折叠导入", "打开文件时折叠导入区块。", true),
                b(
                    "fold_one_line",
                    "折叠单行区块",
                    "允许折叠单行注释/区块。",
                    false,
                ),
                b(
                    "show_folding_outline",
                    "显示折叠大纲",
                    "在结构视图中显示折叠。",
                    true,
                ),
            ],
        )],
        "editor.code.postfix" => vec![sec(
            "后缀补全",
            "配置后缀模板补全。",
            vec![
                b(
                    "enabled",
                    "启用后缀补全",
                    "输入 .if/.for 等后缀展开模板。",
                    true,
                ),
                b(
                    "show_suggestions",
                    "显示模板建议",
                    "自动显示后缀模板候选。",
                    true,
                ),
                i(
                    "expand_delay_ms",
                    "展开延迟（ms）",
                    "范围 0–1000。",
                    0,
                    0,
                    1000,
                ),
            ],
        )],
        _ => fallback_spec(id, title, parent, root),
    }
}

fn tool_domains() -> Vec<SectionSpec> {
    vec![sec(
        "受信任的域",
        "列出允许 IDE 自动访问的域名。",
        vec![
            t(
                "domains",
                "受信任域名",
                "以逗号分隔的域名列表。",
                "plugins.jetbrains.com",
                "plugins.jetbrains.com",
                false,
            ),
            b(
                "allow_all_https",
                "信任所有 HTTPS 域名",
                "关闭后仅信任列表中的域名。",
                false,
            ),
        ],
    )]
}

/// 未逐条列举的语言/框架页：用标题生成与语言服务相关的通用真实选项。
fn fallback_spec(id: &str, title: &str, parent: &str, root: &str) -> Vec<SectionSpec> {
    let is_lang = id.starts_with("language.");
    if is_lang {
        return vec![
            sec(
                "常规",
                "配置该语言/框架的启用方式与语言服务。",
                vec![
                    b(
                        "enabled",
                        "启用此语言支持",
                        "关闭后不再解析或检查对应文件。",
                        true,
                    ),
                    p(
                        "executable",
                        "语言服务或工具路径",
                        "留空使用 PATH 中的默认程序。",
                        "",
                        "例如工具可执行文件",
                        false,
                    ),
                    c(
                        "run_mode",
                        "运行方式",
                        "选择语言服务的启动策略。",
                        "自动检测",
                        &["自动检测", "始终启用", "禁用"],
                    ),
                    i("timeout_seconds", "超时（秒）", "范围 1–300。", 30, 1, 300),
                ],
            ),
            sec(
                "格式化与检查",
                "配置保存时格式化与诊断输出。",
                vec![
                    b(
                        "format_on_save",
                        "保存时格式化",
                        "保存文件时运行格式化工具。",
                        false,
                    ),
                    c(
                        "severity",
                        "问题显示级别",
                        "选择最低显示严重级别。",
                        "警告",
                        &["提示", "警告", "错误"],
                    ),
                ],
            ),
        ];
    }
    // 其他未知叶页（保持真实控件集与持久化）：按标题说明所属区域。
    let _ = (title, parent, root);
    vec![sec(
        "常规",
        "配置此设置页的启用状态与默认行为。",
        vec![
            b(
                "enabled",
                "启用此功能",
                "关闭后 IDE 不主动运行相关功能。",
                true,
            ),
            c(
                "mode",
                "模式",
                "选择默认运行模式。",
                "自动检测",
                ON_OFF_AUTO,
            ),
            i("timeout_seconds", "超时（秒）", "范围 1–600。", 30, 1, 600),
        ],
    )]
}
