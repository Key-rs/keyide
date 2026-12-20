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
        "vcs.perforce" => vec![sec(
            "Perforce",
            "配置 Perforce 客户端与连接。",
            vec![
                p(
                    "executable",
                    "P4 可执行文件",
                    "留空使用 PATH 中的 p4。",
                    "",
                    "例如 C:\\Program Files\\Perforce\\p4.exe",
                    false,
                ),
                b(
                    "p4config",
                    "使用 P4CONFIG",
                    "自动查找目录中的 P4CONFIG 文件。",
                    true,
                ),
                t(
                    "host",
                    "主机",
                    "Perforce 服务器地址。",
                    "",
                    "perforce.example.com:1666",
                    false,
                ),
            ],
        )],

        // ---------------------------------------------------------- 构建/执行/调试
        "build.custom-compiler" => vec![sec(
            "自定义编译器",
            "配置用户自定义编译器命令。",
            vec![
                p(
                    "executable",
                    "编译器路径",
                    "留空使用系统默认编译器。",
                    "",
                    "例如 C:\\llvm\\bin\\clang++.exe",
                    true,
                ),
                t(
                    "args",
                    "编译参数",
                    "以空格分隔的附加参数。",
                    "-O2",
                    "-O2 -Wall",
                    false,
                ),
                b(
                    "auto_detect",
                    "自动检测编译器",
                    "从 PATH 查找可用编译器。",
                    true,
                ),
            ],
        )],
        "build.cmake.python" => vec![sec(
            "CMake Python",
            "配置 CMake 生成器使用的 Python 解释器。",
            vec![
                p(
                    "interpreter",
                    "Python 解释器",
                    "留空使用 PATH 中的 python。",
                    "",
                    "例如 C:\\Python311\\python.exe",
                    false,
                ),
                b("use_venv", "使用虚拟环境", "优先使用工程内 .venv。", false),
            ],
        )],
        "build.meson" => vec![sec(
            "Meson",
            "配置 Meson 构建系统集成。",
            vec![
                p(
                    "executable",
                    "Meson 可执行文件",
                    "留空使用 PATH 中的 meson。",
                    "meson",
                    "meson",
                    false,
                ),
                t(
                    "build_dir",
                    "构建目录",
                    "Meson 构建输出目录。",
                    "build",
                    "build",
                    true,
                ),
                b(
                    "reconfigure",
                    "自动重新配置",
                    "构建文件变更时自动重新配置。",
                    true,
                ),
            ],
        )],
        "build.compiledb" => vec![sec(
            "编译数据库",
            "配置 compile_commands.json 的导出。",
            vec![
                p(
                    "output",
                    "输出文件",
                    "相对工程根目录或绝对路径。",
                    "compile_commands.json",
                    "compile_commands.json",
                    true,
                ),
                b(
                    "include_system",
                    "包含系统头文件",
                    "导出系统头文件路径。",
                    false,
                ),
                b(
                    "auto_export",
                    "自动导出",
                    "构建完成后自动生成编译数据库。",
                    true,
                ),
            ],
        )],
        "build.makefile" => vec![sec(
            "Makefile",
            "配置 Makefile 工程构建。",
            vec![
                p(
                    "executable",
                    "Make 可执行文件",
                    "留空使用 PATH 中的 make。",
                    "make",
                    "make",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "传递给 make 的附加参数。",
                    "-j4",
                    "-j4",
                    false,
                ),
                i("jobs", "并行任务数", "范围 1–64。", 4, 1, 64),
            ],
        )],
        "build.custom-targets" => vec![sec(
            "自定义构建目标",
            "配置工程自定义的构建与部署目标。",
            vec![
                t(
                    "targets",
                    "目标列表",
                    "以逗号分隔的目标名称。",
                    "",
                    "例如 build, test, deploy",
                    false,
                ),
                t(
                    "default_target",
                    "默认目标",
                    "构建按钮默认执行的目标。",
                    "build",
                    "build",
                    false,
                ),
            ],
        )],
        "build.python-interpreter" => vec![sec(
            "Python 解释器",
            "选择运行与调试使用的 Python 解释器。",
            vec![
                p(
                    "interpreter",
                    "解释器路径",
                    "留空使用 PATH 中的 python。",
                    "",
                    "例如 C:\\Python311\\python.exe",
                    false,
                ),
                b("use_venv", "使用虚拟环境", "优先使用工程内 .venv。", false),
                b("auto_detect", "自动检测", "扫描系统与虚拟环境。", true),
            ],
        )],
        "build.docker.registry" => vec![sec(
            "Docker 注册表",
            "配置 Docker 镜像仓库与凭据。",
            vec![
                t(
                    "registry",
                    "默认注册表",
                    "镜像名前缀。",
                    "docker.io",
                    "docker.io",
                    true,
                ),
                t(
                    "username",
                    "用户名",
                    "登录仓库使用的用户名。",
                    "",
                    "username",
                    false,
                ),
                c(
                    "auth",
                    "认证方式",
                    "选择凭据存储方式。",
                    "Docker 配置",
                    &["Docker 配置", "凭据助手", "匿名"],
                ),
            ],
        )],
        "build.docker.console" => vec![sec(
            "Docker 控制台",
            "配置 Docker 命令输出控制台。",
            vec![
                i(
                    "buffer_lines",
                    "缓冲行数",
                    "范围 100–100000。",
                    2000,
                    100,
                    100000,
                ),
                b(
                    "show_timestamps",
                    "显示时间戳",
                    "在每条命令输出前显示时间。",
                    true,
                ),
            ],
        )],
        "build.docker.compose" => vec![sec(
            "Docker Compose",
            "配置 Compose 文件与默认项目名。",
            vec![
                p(
                    "file",
                    "Compose 文件",
                    "相对工程根目录的 compose 文件。",
                    "docker-compose.yml",
                    "docker-compose.yml",
                    true,
                ),
                t(
                    "project_name",
                    "项目名称",
                    "留空使用目录名。",
                    "",
                    "例如 keyide-dev",
                    false,
                ),
                b(
                    "remove_volumes",
                    "停止时移除卷",
                    "down 时使用 -v 移除匿名卷。",
                    false,
                ),
            ],
        )],
        "build.python-console" => vec![sec(
            "Python 控制台",
            "配置交互式 Python 控制台。",
            vec![
                b(
                    "show_on_start",
                    "启动时显示控制台",
                    "运行 Python 工程时自动打开控制台。",
                    false,
                ),
                i(
                    "buffer_lines",
                    "缓冲行数",
                    "范围 100–100000。",
                    2000,
                    100,
                    100000,
                ),
                b(
                    "auto_import",
                    "自动导入标准库",
                    "启动时预导入常用模块。",
                    true,
                ),
            ],
        )],
        "build.cloud" => vec![sec(
            "云",
            "配置云开发工具包的默认提供商。",
            vec![
                c(
                    "provider",
                    "云提供商",
                    "选择默认云 SDK。",
                    "无",
                    &["无", "AWS", "Google Cloud", "Azure"],
                ),
                p(
                    "config",
                    "配置目录",
                    "存放云凭据的目录。",
                    "",
                    "例如 C:\\Users\\me\\.aws",
                    false,
                ),
                t(
                    "region",
                    "默认区域",
                    "SDK 使用的区域。",
                    "us-east-1",
                    "us-east-1",
                    false,
                ),
            ],
        )],
        "build.dynamic-analysis.valgrind" => vec![sec(
            "Valgrind",
            "配置 Valgrind 内存与线程检查。",
            vec![
                p(
                    "executable",
                    "Valgrind 可执行文件",
                    "留空使用 PATH 中的 valgrind。",
                    "valgrind",
                    "valgrind",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "附加命令行参数。",
                    "--leak-check=full",
                    "--leak-check=full",
                    false,
                ),
                b(
                    "enabled",
                    "启用 Valgrind 集成",
                    "在运行菜单中显示 Valgrind 配置。",
                    true,
                ),
            ],
        )],
        "build.dynamic-analysis.sanitizers" => vec![sec(
            "Sanitizers",
            "配置编译器 Sanitizer 选项。",
            vec![
                b(
                    "address",
                    "启用 AddressSanitizer",
                    "检测内存越界与释放后使用。",
                    false,
                ),
                b(
                    "undefined",
                    "启用 UndefinedBehaviorSanitizer",
                    "检测未定义行为。",
                    false,
                ),
                b("thread", "启用 ThreadSanitizer", "检测数据竞争。", false),
            ],
        )],
        "build.dynamic-analysis.profiler" => vec![sec(
            "性能分析器",
            "配置 CPU 采样与性能分析。",
            vec![
                i(
                    "sample_rate_hz",
                    "采样频率（Hz）",
                    "范围 100–10000。",
                    1000,
                    100,
                    10000,
                ),
                b(
                    "record_call_stacks",
                    "记录调用栈",
                    "采样时收集栈回溯。",
                    true,
                ),
                p(
                    "output",
                    "输出文件",
                    "分析结果保存路径。",
                    "profile.pb",
                    "profile.pb",
                    false,
                ),
            ],
        )],
        "build.embedded.rtos" => vec![sec(
            "RTOS 支持",
            "配置实时操作系统的构建集成。",
            vec![
                c(
                    "rtos",
                    "RTOS",
                    "选择目标实时操作系统。",
                    "FreeRTOS",
                    &["FreeRTOS", "Zephyr", "ThreadX", "无"],
                ),
                p(
                    "sdk_path",
                    "RTOS SDK 路径",
                    "SDK 根目录。",
                    "",
                    "例如 C:\\rtos-sdk",
                    false,
                ),
            ],
        )],
        "build.embedded.qnx" => vec![sec(
            "QNX OS",
            "配置 QNX Neutrino 工具链。",
            vec![
                p(
                    "qnx_host",
                    "QNX_HOST",
                    "QNX 主机工具目录。",
                    "",
                    "例如 C:\\qnx700\\host",
                    false,
                ),
                p(
                    "qnx_target",
                    "QNX_TARGET",
                    "QNX 目标平台目录。",
                    "",
                    "例如 C:\\qnx700\\target",
                    false,
                ),
                b(
                    "auto_env",
                    "自动设置环境变量",
                    "构建时注入 QNX_HOST/QNX_TARGET。",
                    true,
                ),
            ],
        )],
        "build.embedded.stm32" => vec![sec(
            "STM32",
            "配置 STM32CubeMX 集成。",
            vec![
                p(
                    "cubemx",
                    "STM32CubeMX 路径",
                    "STM32CubeMX 可执行文件。",
                    "",
                    "例如 C:\\ST\\STM32CubeMX.exe",
                    false,
                ),
                p(
                    "toolchain",
                    "工具链目录",
                    "ARM GCC 工具链目录。",
                    "",
                    "例如 C:\\ST\\toolchains\\arm-gcc",
                    false,
                ),
                b(
                    "auto_generate",
                    "自动生成代码",
                    "保存 .ioc 时重新生成工程。",
                    false,
                ),
            ],
        )],
        "build.embedded.west" => vec![sec(
            "West",
            "配置 Zephyr West 构建工具。",
            vec![
                p(
                    "west",
                    "West 可执行文件",
                    "留空使用 PATH 中的 west。",
                    "west",
                    "west",
                    false,
                ),
                p(
                    "workspace",
                    "工作区目录",
                    "West 工作区根目录。",
                    "",
                    "例如 D:\\zephyr-workspace",
                    false,
                ),
                t(
                    "board",
                    "默认开发板",
                    "west build 使用的 board 名。",
                    "",
                    "例如 nrf52840dk_nrf52840",
                    false,
                ),
            ],
        )],
        "build.tools.cargo" => vec![sec(
            "Cargo",
            "配置 Cargo 构建行为。",
            vec![
                p(
                    "executable",
                    "Cargo 可执行文件",
                    "留空使用 PATH 中的 cargo。",
                    "cargo",
                    "cargo",
                    false,
                ),
                b("offline", "离线模式", "构建时传递 --offline。", false),
                t(
                    "features",
                    "特性",
                    "以逗号分隔的 Cargo feature。",
                    "",
                    "例如 default, serde",
                    false,
                ),
                choice_target(),
            ],
        )],
        "build.tools.make" => vec![sec(
            "Make 工具",
            "配置外部构建工具 Make。",
            vec![
                p(
                    "executable",
                    "Make 可执行文件",
                    "留空使用 PATH 中的 make。",
                    "make",
                    "make",
                    false,
                ),
                i("jobs", "并行任务数", "范围 1–64。", 4, 1, 64),
                t("args", "参数", "附加命令行参数。", "", "例如 -j4", false),
            ],
        )],
        "build.env-dashboard" => vec![sec(
            "环境仪表板",
            "配置环境变量总览面板。",
            vec![
                b(
                    "enabled",
                    "启用环境仪表板",
                    "在工具窗中显示环境变量面板。",
                    true,
                ),
                i(
                    "refresh_seconds",
                    "刷新间隔（秒）",
                    "范围 1–600。",
                    10,
                    1,
                    600,
                ),
            ],
        )],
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
        "build.debugger.python.renderers" => vec![sec(
            "Python 类型渲染器",
            "配置调试时变量的类型渲染方式。",
            vec![
                b(
                    "enabled",
                    "启用类型渲染器",
                    "在变量视图中格式化显示 Python 对象。",
                    true,
                ),
                b("show_type", "显示类型名称", "在变量值旁显示类型。", true),
            ],
        )],
        "build.debugger.python.console" => vec![sec(
            "Python 调试控制台",
            "配置调试会话中的 Python 控制台。",
            vec![
                b(
                    "enabled",
                    "启用调试控制台",
                    "暂停时可在控制台执行表达式。",
                    true,
                ),
                i(
                    "history_size",
                    "历史记录条数",
                    "范围 10–1000。",
                    100,
                    10,
                    1000,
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
        "build.deploy" => vec![sec(
            "部署",
            "配置构建产物的部署目标。",
            vec![
                c(
                    "transport",
                    "传输方式",
                    "选择部署到远程的方式。",
                    "本地",
                    &["本地", "SSH", "SFTP"],
                ),
                t(
                    "target",
                    "目标路径",
                    "部署目标目录或主机。",
                    "",
                    "例如 user@host:/opt/app",
                    false,
                ),
                b(
                    "deploy_on_build",
                    "构建后自动部署",
                    "构建成功后自动执行部署。",
                    false,
                ),
            ],
        )],

        // ---------------------------------------------------------- 语言与框架
        "language.cpp.clangd" => vec![sec(
            "Clangd",
            "配置 clangd 语言服务器。",
            vec![
                p(
                    "executable",
                    "clangd 可执行文件",
                    "留空使用 PATH 中的 clangd。",
                    "clangd",
                    "clangd",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "附加启动参数。",
                    "--background-index",
                    "--background-index",
                    false,
                ),
                b(
                    "compdb",
                    "使用 compile_commands.json",
                    "从编译数据库读取编译参数。",
                    true,
                ),
                c(
                    "completion",
                    "补全模式",
                    "选择补全详细程度。",
                    "标准",
                    &["标准", "详细", "仅签名"],
                ),
                i("timeout_seconds", "超时（秒）", "范围 1–120。", 30, 1, 120),
            ],
        )],
        "language.cpp.clang-tidy" => vec![sec(
            "Clang-Tidy",
            "配置 clang-tidy 静态检查。",
            vec![
                p(
                    "executable",
                    "clang-tidy 可执行文件",
                    "留空使用 PATH 中的 clang-tidy。",
                    "clang-tidy",
                    "clang-tidy",
                    false,
                ),
                t(
                    "checks",
                    "检查项",
                    "clang-tidy checks 表达式。",
                    "-*,bugprone-*,performance-*",
                    "-*,bugprone-*",
                    true,
                ),
                b(
                    "run_on_save",
                    "保存时运行",
                    "保存文件后运行 clang-tidy。",
                    false,
                ),
                c(
                    "severity",
                    "最低严重级别",
                    "低于该级别的问题不显示。",
                    "警告",
                    &["提示", "警告", "错误"],
                ),
            ],
        )],
        "language.cpp.general" => vec![sec(
            "C/C++ 常规",
            "配置 C/C++ 项目解析与索引。",
            vec![
                c(
                    "standard",
                    "C++ 标准",
                    "选择默认 C++ 语言标准。",
                    "C++17",
                    &["C++11", "C++14", "C++17", "C++20", "C++23"],
                ),
                b("indexing", "启用索引", "后台解析并索引项目文件。", true),
                i("index_threads", "索引线程数", "范围 1–32。", 4, 1, 32),
            ],
        )],
        "language.cpp.codegen" => vec![sec(
            "代码生成",
            "配置 C/C++ 编译代码生成选项。",
            vec![
                b("debug_info", "生成调试信息", "传递 -g 编译选项。", true),
                c(
                    "optimization",
                    "优化级别",
                    "选择默认优化等级。",
                    "-O0",
                    &["-O0", "-O1", "-O2", "-Os"],
                ),
                b(
                    "frame_pointer",
                    "保留帧指针",
                    "传递 -fno-omit-frame-pointer。",
                    false,
                ),
            ],
        )],
        "language.cpp.includes" => vec![sec(
            "include 顺序",
            "配置头文件解析与 #include 补全。",
            vec![
                c(
                    "order",
                    "解析顺序",
                    "选择系统头与项目头的优先顺序。",
                    "项目优先",
                    &["项目优先", "系统优先"],
                ),
                b(
                    "auto_include",
                    "自动补全 #include",
                    "使用符号时自动插入 include。",
                    true,
                ),
                p(
                    "extra_dir",
                    "额外包含目录",
                    "留空不添加。",
                    "",
                    "例如 include",
                    false,
                ),
            ],
        )],
        "language.cpp.internal" => vec![sec(
            "内部选项",
            "C/C++ 解析器的高级诊断选项。",
            vec![
                t(
                    "defines",
                    "预定义宏",
                    "以分号分隔的 NAME=VALUE。",
                    "",
                    "例如 DEBUG=1",
                    false,
                ),
                t(
                    "include_paths",
                    "包含路径",
                    "以分号分隔的目录。",
                    "",
                    "例如 C:\\sdk\\include",
                    false,
                ),
                b(
                    "disable_cache",
                    "禁用解析缓存",
                    "调试解析问题时禁用缓存。",
                    false,
                ),
            ],
        )],
        "language.qml" => vec![sec(
            "QML",
            "配置 QML 语言支持。",
            vec![
                p(
                    "qmllint",
                    "qmllint 可执行文件",
                    "留空使用 PATH 中的 qmllint。",
                    "qmllint",
                    "qmllint",
                    false,
                ),
                b(
                    "auto_detect",
                    "自动检测 Qt 版本",
                    "根据工程文件推断 Qt 版本。",
                    true,
                ),
                c(
                    "version",
                    "QML 版本",
                    "默认 QML 语言版本。",
                    "Qt 6",
                    &["Qt 5", "Qt 6"],
                ),
            ],
        )],
        "language.rust.linter" => vec![sec(
            "外部 Linter",
            "配置 Rust 外部静态检查命令。",
            vec![
                p(
                    "program",
                    "可执行文件",
                    "默认使用 cargo。",
                    "cargo",
                    "cargo",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "传递给 Linter 的参数。",
                    "clippy --all-targets",
                    "clippy --all-targets",
                    false,
                ),
                b("on_save", "保存时检查", "保存文件后运行 Linter。", false),
            ],
        )],
        "language.rust.rustfmt" => vec![sec(
            "Rustfmt",
            "配置 rustfmt 代码格式化。",
            vec![
                p(
                    "executable",
                    "rustfmt 可执行文件",
                    "留空使用 cargo fmt。",
                    "rustfmt",
                    "rustfmt",
                    false,
                ),
                b(
                    "format_on_save",
                    "保存时格式化",
                    "保存 Rust 文件时自动格式化。",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "留空使用工程根目录 rustfmt.toml。",
                    "",
                    "rustfmt.toml",
                    false,
                ),
            ],
        )],
        "language.rust.cargo" => vec![sec(
            "Cargo",
            "配置 Rust 语言服务的 Cargo 行为。",
            vec![
                p(
                    "cargo",
                    "Cargo 可执行文件",
                    "留空使用 PATH 中的 cargo。",
                    "cargo",
                    "cargo",
                    false,
                ),
                t(
                    "features",
                    "特性",
                    "以逗号分隔的 feature。",
                    "",
                    "例如 default, serde",
                    false,
                ),
                b("offline", "离线模式", "不访问网络获取依赖。", false),
                c(
                    "target",
                    "目标",
                    "选择编译目标来源。",
                    "自动",
                    &["自动", "Host", "自定义目标"],
                ),
            ],
        )],
        "language.devicetree" => vec![sec(
            "Devicetree",
            "配置设备树源码支持。",
            vec![
                p(
                    "dtc",
                    "dtc 可执行文件",
                    "留空使用 PATH 中的 dtc。",
                    "dtc",
                    "dtc",
                    false,
                ),
                t(
                    "include_dirs",
                    "包含目录",
                    "以分号分隔的 dtsi 搜索路径。",
                    "",
                    "例如 dts/include",
                    false,
                ),
                b("bindings", "启用绑定检查", "校验 YAML 绑定。", true),
            ],
        )],
        "language.javascript.libs" => vec![sec(
            "库",
            "配置 JavaScript 可见的库与类型定义。",
            vec![
                t(
                    "libraries",
                    "库列表",
                    "以逗号分隔的库名称。",
                    "HTML, DOM",
                    "例如 HTML, DOM",
                    false,
                ),
                b(
                    "from_package_json",
                    "从 package.json 读取",
                    "自动读取工程依赖作为库。",
                    true,
                ),
                b("download_docs", "下载文档", "为库下载类型与文档。", false),
            ],
        )],
        "language.javascript.eslint" => vec![sec(
            "ESLint",
            "配置 ESLint 集成。",
            vec![
                p(
                    "executable",
                    "ESLint 可执行文件",
                    "留空使用工程 node_modules 或 PATH。",
                    "eslint",
                    "eslint",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "ESLint 配置文件路径。",
                    "",
                    ".eslintrc.json",
                    false,
                ),
                b(
                    "fix_on_save",
                    "保存时自动修复",
                    "运行 eslint --fix。",
                    false,
                ),
                c(
                    "run_mode",
                    "运行方式",
                    "选择 ESLint 执行方式。",
                    "按需",
                    &["按需", "保存时", "手动"],
                ),
            ],
        )],
        "language.javascript.jshint" => vec![sec(
            "JSHint",
            "配置 JSHint 集成。",
            vec![
                p(
                    "executable",
                    "JSHint 可执行文件",
                    "留空使用 PATH 中的 jshint。",
                    "jshint",
                    "jshint",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "留空使用 .jshintrc。",
                    "",
                    ".jshintrc",
                    false,
                ),
                b(
                    "enabled",
                    "启用 JSHint",
                    "在编辑器中显示 JSHint 问题。",
                    true,
                ),
            ],
        )],
        "language.javascript.templates" => vec![sec(
            "模板",
            "配置 JavaScript 框架模板语言支持。",
            vec![
                c(
                    "framework",
                    "模板框架",
                    "选择默认模板引擎。",
                    "React",
                    &["React", "Vue", "Angular", "无"],
                ),
                t(
                    "extensions",
                    "文件扩展名",
                    "以分号分隔的扩展名。",
                    "jsx;tsx",
                    "jsx;tsx",
                    false,
                ),
                b("typescript", "使用 TypeScript", "启用 TS 模板语法。", true),
            ],
        )],
        "language.javascript.storybook" => vec![sec(
            "Storybook",
            "配置 Storybook 预览与运行。",
            vec![
                p(
                    "executable",
                    "Storybook 命令",
                    "留空使用 npx storybook。",
                    "storybook",
                    "storybook",
                    false,
                ),
                i("port", "端口", "范围 1024–65535。", 6006, 1024, 65535),
                b(
                    "auto_start",
                    "自动启动",
                    "打开 story 文件时启动 Storybook。",
                    false,
                ),
            ],
        )],
        "language.javascript.prettier" => vec![sec(
            "Prettier",
            "配置 Prettier 代码格式化。",
            vec![
                p(
                    "executable",
                    "Prettier 可执行文件",
                    "留空使用工程 node_modules 或 PATH。",
                    "prettier",
                    "prettier",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "Prettier 配置路径。",
                    "",
                    ".prettierrc",
                    false,
                ),
                b(
                    "format_on_save",
                    "保存时格式化",
                    "保存文件时运行 Prettier。",
                    false,
                ),
            ],
        )],
        "language.javascript.styled-components" => vec![sec(
            "样式化组件",
            "配置 CSS-in-JS 语法支持。",
            vec![
                b(
                    "enabled",
                    "启用插件",
                    "为模板字符串提供 CSS 高亮与补全。",
                    true,
                ),
                c(
                    "syntax",
                    "语法",
                    "选择样式语法。",
                    "css",
                    &["css", "ts", "react"],
                ),
                b("completion", "自动补全", "在样式块中补全属性。", true),
            ],
        )],
        "language.javascript.vite" => vec![sec(
            "Vite",
            "配置 Vite 开发服务器。",
            vec![
                p(
                    "config",
                    "配置文件",
                    "留空使用 vite.config.js。",
                    "vite.config.js",
                    "vite.config.ts",
                    false,
                ),
                i("port", "端口", "范围 1024–65535。", 5173, 1024, 65535),
                b("auto_start", "自动启动", "运行配置时自动启动 Vite。", true),
            ],
        )],
        "language.javascript.webpack" => vec![sec(
            "Webpack",
            "配置 Webpack 构建集成。",
            vec![
                p(
                    "config",
                    "配置文件",
                    "留空使用 webpack.config.js。",
                    "webpack.config.js",
                    "webpack.config.js",
                    false,
                ),
                b("watch", "监听模式", "启用构建监听。", false),
                t(
                    "mode",
                    "构建模式",
                    "development 或 production。",
                    "development",
                    "development",
                    false,
                ),
            ],
        )],
        "language.js-runtime" => vec![sec(
            "JavaScript 运行时",
            "配置 Node.js 与包管理器路径。",
            vec![
                p(
                    "node",
                    "Node.js 可执行文件",
                    "留空使用 PATH 中的 node。",
                    "node",
                    "node",
                    false,
                ),
                p(
                    "npm",
                    "npm 可执行文件",
                    "留空使用 PATH 中的 npm。",
                    "npm",
                    "npm",
                    false,
                ),
                c(
                    "package_manager",
                    "包管理器",
                    "选择默认包管理器。",
                    "npm",
                    &["npm", "pnpm", "yarn", "bun"],
                ),
            ],
        )],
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
        "language.nodejs" => vec![sec(
            "Node.js",
            "配置 Node.js 解释器与内存限制。",
            vec![
                p(
                    "node",
                    "Node.js 解释器",
                    "留空使用 PATH 中的 node。",
                    "node",
                    "node",
                    false,
                ),
                p(
                    "npm",
                    "npm 可执行文件",
                    "留空使用 PATH 中的 npm。",
                    "npm",
                    "npm",
                    false,
                ),
                i(
                    "max_memory_mb",
                    "最大内存（MB）",
                    "范围 256–65536。",
                    2048,
                    256,
                    65536,
                ),
            ],
        )],
        "language.platformio" => vec![sec(
            "PlatformIO",
            "配置 PlatformIO Core 集成。",
            vec![
                p(
                    "pio",
                    "PlatformIO Core 路径",
                    "留空使用 PATH 中的 pio。",
                    "pio",
                    "pio",
                    false,
                ),
                p(
                    "project_dir",
                    "工程目录",
                    "留空使用当前工程根目录。",
                    "",
                    "例如 firmware",
                    false,
                ),
                b(
                    "auto_init",
                    "自动初始化",
                    "打开平台工程时初始化 PlatformIO。",
                    true,
                ),
            ],
        )],
        "language.sql-dialects" => vec![sec(
            "SQL 方言",
            "配置 SQL 编辑器使用的默认方言。",
            vec![
                c(
                    "dialect",
                    "方言",
                    "选择默认 SQL 方言。",
                    "SQLite",
                    &["SQLite", "PostgreSQL", "MySQL", "Oracle", "SQL Server"],
                ),
                b("auto_detect", "自动检测方言", "根据数据源推断方言。", true),
            ],
        )],
        "language.sql-scopes" => vec![sec(
            "SQL 解析作用域",
            "配置 SQL 符号解析范围。",
            vec![
                c(
                    "scope",
                    "作用域",
                    "选择 SQL 解析范围。",
                    "整个脚本",
                    &["整个脚本", "当前文件", "当前语句"],
                ),
                t(
                    "pattern",
                    "限定模式",
                    "用于匹配数据库对象的模式。",
                    "public",
                    "public",
                    false,
                ),
            ],
        )],
        "language.typescript.angular" => vec![sec(
            "Angular",
            "配置 Angular 模板与编译器集成。",
            vec![
                p("cli", "Angular CLI", "留空使用 npx ng。", "ng", "ng", false),
                b(
                    "strict_templates",
                    "严格模板检查",
                    "启用 Angular 严格模板类型检查。",
                    true,
                ),
                p(
                    "tsconfig",
                    "tsconfig 路径",
                    "相对工程根目录。",
                    "tsconfig.json",
                    "tsconfig.json",
                    false,
                ),
            ],
        )],
        "language.typescript.tslint" => vec![sec(
            "TSLint",
            "配置 TSLint 集成。",
            vec![
                p(
                    "executable",
                    "TSLint 可执行文件",
                    "留空使用工程 node_modules。",
                    "tslint",
                    "tslint",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "TSLint 配置路径。",
                    "tslint.json",
                    "tslint.json",
                    false,
                ),
                b(
                    "fix_on_save",
                    "保存时修复",
                    "保存时运行 tslint --fix。",
                    false,
                ),
            ],
        )],
        "language.typescript.vue" => vec![sec(
            "Vue",
            "配置 Vue 单文件组件支持。",
            vec![
                b("enabled", "启用 Vue 支持", "识别 .vue 文件。", true),
                c(
                    "version",
                    "Vue 版本",
                    "选择 Vue 主版本。",
                    "Vue 3",
                    &["Vue 2", "Vue 3"],
                ),
                p(
                    "vue_tsc",
                    "vue-tsc 可执行文件",
                    "留空使用 npx vue-tsc。",
                    "vue-tsc",
                    "vue-tsc",
                    false,
                ),
            ],
        )],
        "language.xslt" => vec![sec(
            "XSLT",
            "配置 XSLT 转换与验证。",
            vec![
                p(
                    "processor",
                    "XSLT 处理器",
                    "例如 xsltproc 或 saxon。",
                    "xsltproc",
                    "xsltproc",
                    false,
                ),
                b("validate", "启用验证", "转换前验证 XSLT 语法。", true),
            ],
        )],
        "language.xslt-assoc" => vec![sec(
            "XSLT 文件关联",
            "配置 XSLT 与 XML 文件的关联扩展名。",
            vec![
                t(
                    "extensions",
                    "关联扩展名",
                    "以分号分隔。",
                    "xsl;xslt",
                    "xsl;xslt",
                    true,
                ),
                b("auto_assoc", "自动关联", "根据根元素自动识别 XSLT。", true),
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
        "language.stylesheets.dialects" => vec![sec(
            "样式表方言",
            "配置 CSS 预处理方言检测。",
            vec![
                c(
                    "dialect",
                    "方言",
                    "选择默认样式表方言。",
                    "自动检测",
                    &["自动检测", "CSS", "SCSS", "Sass", "Less"],
                ),
                b(
                    "detect",
                    "按文件内容检测",
                    "忽略扩展名并根据内容推断。",
                    true,
                ),
            ],
        )],
        "language.stylesheets.stylelint" => vec![sec(
            "Stylelint",
            "配置 Stylelint 集成。",
            vec![
                p(
                    "executable",
                    "Stylelint 可执行文件",
                    "留空使用工程 node_modules。",
                    "stylelint",
                    "stylelint",
                    false,
                ),
                p(
                    "config",
                    "配置文件",
                    "Stylelint 配置路径。",
                    "",
                    ".stylelintrc",
                    false,
                ),
                b(
                    "run_on_save",
                    "保存时检查",
                    "保存样式文件时运行 Stylelint。",
                    false,
                ),
            ],
        )],
        "language.stylesheets.tailwind" => vec![sec(
            "Tailwind CSS",
            "配置 Tailwind CSS 语言支持。",
            vec![
                p(
                    "config",
                    "配置文件",
                    "Tailwind 配置文件。",
                    "tailwind.config.js",
                    "tailwind.config.js",
                    false,
                ),
                b(
                    "completion",
                    "类名补全",
                    "在 class 属性中补全 Tailwind 类。",
                    true,
                ),
            ],
        )],
        "language.python.type-engine" => vec![sec(
            "类型引擎",
            "配置 Python 类型检查后端。",
            vec![
                c(
                    "engine",
                    "类型检查器",
                    "选择类型检查引擎。",
                    "Pyright",
                    &["Pyright", "Pytype", "Mypy", "无"],
                ),
                b("strict", "严格模式", "启用完整类型检查。", false),
                i("timeout_seconds", "超时（秒）", "范围 1–300。", 30, 1, 300),
            ],
        )],
        "language.python.docs" => vec![sec(
            "外部文档",
            "配置 Python 文档来源。",
            vec![
                c(
                    "source",
                    "文档源",
                    "选择文档检索方式。",
                    "内置文档",
                    &["内置文档", "本地文件", "远程 URL"],
                ),
                t(
                    "url",
                    "文档 URL",
                    "远程文档地址。",
                    "https://docs.python.org/3/",
                    "https://docs.python.org/3/",
                    false,
                ),
            ],
        )],
        "language.python.repositories" => vec![sec(
            "包仓库",
            "配置 Python 包索引与缓存。",
            vec![
                t(
                    "url",
                    "包仓库 URL",
                    "默认 PyPI 索引地址。",
                    "https://pypi.org/simple",
                    "https://pypi.org/simple",
                    true,
                ),
                b("use_cache", "使用本地缓存", "缓存下载的包元数据。", true),
            ],
        )],
        "language.python.tools.integrated" => vec![sec(
            "集成工具",
            "配置内置 Python 格式化与检查工具。",
            vec![
                b(
                    "enabled",
                    "启用集成工具",
                    "使用内置工具运行格式化与检查。",
                    true,
                ),
                c(
                    "tools",
                    "工具集",
                    "选择默认工具链。",
                    "ruff",
                    &["ruff", "black+isort", "flake8"],
                ),
                t(
                    "args",
                    "参数",
                    "附加命令行参数。",
                    "",
                    "--line-length 100",
                    false,
                ),
            ],
        )],
        "language.python.tools.external" => vec![sec(
            "外部工具",
            "配置外部 Python 工具命令。",
            vec![
                p(
                    "executable",
                    "可执行文件",
                    "外部工具路径。",
                    "",
                    "例如 ruff",
                    false,
                ),
                t(
                    "args",
                    "参数",
                    "以空格分隔的参数。",
                    "",
                    "check --fix",
                    false,
                ),
                b(
                    "in_terminal",
                    "在终端中运行",
                    "将工具输出显示在终端。",
                    false,
                ),
            ],
        )],
        "language.python.tools.managers" => vec![sec(
            "包管理器",
            "配置 Python 包管理器与虚拟环境。",
            vec![
                c(
                    "manager",
                    "包管理器",
                    "选择默认包管理器。",
                    "pip",
                    &["pip", "uv", "poetry", "pipenv", "pdm"],
                ),
                p(
                    "venv",
                    "虚拟环境目录",
                    "留空自动查找 .venv。",
                    "",
                    "例如 .venv",
                    false,
                ),
            ],
        )],

        // ---------------------------------------------------------- MCP 服务器 / Air
        "ai.air.agent-ui" => air(vec![
            b(
                "enabled",
                "显示智能体面板",
                "在工具窗中显示 Air 智能体界面。",
                true,
            ),
            c(
                "density",
                "界面密度",
                "选择面板信息密度。",
                "标准",
                &["紧凑", "标准", "宽松"],
            ),
            b(
                "show_shortcuts",
                "显示快捷键提示",
                "在按钮旁显示快捷键。",
                true,
            ),
        ]),
        "ai.air.accounts" => air(vec![
            t(
                "account",
                "默认帐户",
                "Air 使用的帐户标识。",
                "",
                "例如 team@example.com",
                false,
            ),
            c(
                "auth",
                "登录方式",
                "选择 Air 身份验证方式。",
                "本地令牌",
                &["本地令牌", "浏览器登录", "环境变量"],
            ),
            b("remember", "记住帐户", "在配置目录保存帐户选择。", true),
        ]),
        "ai.air.mcp-servers" => air(vec![
            t(
                "servers",
                "MCP 服务器列表",
                "每行一个 `名称=命令` 定义。",
                "",
                "例如 fs=npx -y @modelcontextprotocol/server-filesystem",
                false,
            ),
            b(
                "auto_start",
                "启动时自动连接",
                "打开 IDE 时启动已配置的 MCP 服务器。",
                true,
            ),
            i(
                "timeout_seconds",
                "连接超时（秒）",
                "范围 1–300。",
                30,
                1,
                300,
            ),
        ]),
        "ai.air.sessions" => air(vec![
            i("retention_days", "会话保留天数", "范围 1–365。", 30, 1, 365),
            b(
                "restore",
                "启动时恢复上次会话",
                "重新打开上次关闭时的会话。",
                true,
            ),
            i("max_sessions", "最大会话数", "范围 1–500。", 50, 1, 500),
        ]),
        "ai.air.terminal-sessions" => air(vec![
            b("enabled", "启用终端会话", "允许智能体读取终端会话。", true),
            i(
                "scrollback_lines",
                "回滚行数",
                "范围 100–100000。",
                2000,
                100,
                100000,
            ),
            b(
                "share_output",
                "与智能体共享输出",
                "将终端输出作为上下文。",
                false,
            ),
        ]),
        "ai.air.storage" => air(vec![
            p(
                "directory",
                "存储目录",
                "留空使用 IDE 配置目录。",
                "",
                "例如 C:\\Users\\me\\.keyide\\air",
                false,
            ),
            i(
                "max_size_mb",
                "最大容量（MB）",
                "范围 10–102400。",
                1024,
                10,
                102400,
            ),
            b("compress", "压缩历史记录", "定期压缩旧会话数据。", true),
        ]),
        "ai.air.advanced" => air(vec![
            c(
                "log_level",
                "日志级别",
                "Air 日志详细程度。",
                "信息",
                LOG_LEVELS,
            ),
            t(
                "proxy",
                "代理",
                "留空使用 IDE HTTP 代理。",
                "",
                "http://localhost:8080",
                false,
            ),
            b("telemetry", "发送诊断数据", "默认关闭。", false),
        ]),
        "ai.air.local-apps" => air(vec![
            b("enabled", "允许本地应用", "允许智能体启动本地应用。", true),
            t(
                "allowlist",
                "允许的应用",
                "以逗号分隔的可执行文件名。",
                "",
                "例如 cargo, git, python",
                false,
            ),
            b("confirm", "启动前确认", "每次启动本地应用前询问。", true),
        ]),
        "ai.air.worktree" => air(vec![
            b(
                "enabled",
                "启用工作树隔离",
                "在独立工作树中运行智能体任务。",
                false,
            ),
            p(
                "root",
                "工作树根目录",
                "留空使用系统临时目录。",
                "",
                "例如 .air/worktrees",
                false,
            ),
            b("cleanup", "结束后清理", "任务完成后删除临时工作树。", true),
        ]),
        "ai.air.commit-message" => air(vec![
            b(
                "generate",
                "生成提交消息",
                "根据暂存更改生成提交消息。",
                true,
            ),
            c(
                "style",
                "消息风格",
                "选择提交消息格式。",
                "约定式提交",
                &["约定式提交", "简洁", "详细"],
            ),
            t(
                "language",
                "输出语言",
                "生成消息使用的语言。",
                "简体中文",
                "简体中文",
                false,
            ),
        ]),
        "ai.air.chat" => air(vec![
            c(
                "model",
                "默认模型",
                "选择聊天使用的默认模型。",
                "继承当前",
                &["继承当前", "快速", "均衡", "深入"],
            ),
            i(
                "context_messages",
                "上下文消息数",
                "范围 1–100。",
                20,
                1,
                100,
            ),
            b("stream", "流式输出", "逐步显示模型响应。", true),
        ]),
        "ai.air.remote-control" => air(vec![
            b(
                "enabled",
                "启用远程控制",
                "允许远程客户端控制智能体会话。",
                false,
            ),
            t(
                "host",
                "监听地址",
                "远程控制服务绑定地址。",
                "127.0.0.1",
                "127.0.0.1",
                true,
            ),
            i("port", "端口", "范围 1024–65535。", 8642, 1024, 65535),
        ]),
        "ai.air.hooks" => air(vec![
            b(
                "enabled",
                "启用钩子",
                "在智能体生命周期事件运行钩子。",
                true,
            ),
            t(
                "commands",
                "钩子命令",
                "每行一个命令定义。",
                "",
                "例如 pre-commit=git status",
                false,
            ),
            i(
                "timeout_seconds",
                "钩子超时（秒）",
                "范围 1–120。",
                10,
                1,
                120,
            ),
        ]),
        "ai.mcp-server.tools" => vec![sec(
            "公开的工具",
            "选择向 MCP 客户端公开的 IDE 工具。",
            vec![
                b(
                    "file_tools",
                    "公开文件工具",
                    "允许读取与搜索工程文件。",
                    true,
                ),
                b(
                    "terminal_tools",
                    "公开终端工具",
                    "允许在终端执行命令，默认关闭。",
                    false,
                ),
                t(
                    "enabled_tools",
                    "自定义工具列表",
                    "以逗号分隔的工具名。",
                    "",
                    "例如 open_file, search_symbols",
                    false,
                ),
            ],
        )],
        "ai.skills" => vec![sec(
            "技能",
            "配置智能体可用的技能目录与执行策略。",
            vec![
                p(
                    "directory",
                    "技能目录",
                    "留空使用默认技能目录。",
                    "",
                    "例如 .keyide/skills",
                    false,
                ),
                b(
                    "auto_load",
                    "自动加载技能",
                    "会话开始时加载已启用技能。",
                    true,
                ),
                b(
                    "confirm",
                    "执行前确认",
                    "运行技能中的命令前请求确认。",
                    true,
                ),
            ],
        )],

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
        "tools.ai-assistant" => vec![sec(
            "AI Assistant",
            "配置 AI 助手功能入口。",
            vec![
                b(
                    "enabled",
                    "启用 AI 助手",
                    "在工具窗与编辑器工具栏显示入口。",
                    false,
                ),
                c(
                    "mode",
                    "建议模式",
                    "选择代码建议触发方式。",
                    "手动",
                    &["手动", "自动", "关闭"],
                ),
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
        "database.query-execution.results" => vec![sec(
            "查询结果",
            "配置 SQL 查询结果的显示与分页。",
            vec![
                i("page_size", "每页行数", "范围 10–10000。", 500, 10, 10000),
                b(
                    "show_null_as",
                    "以特殊颜色显示 NULL",
                    "NULL 值使用弱化颜色。",
                    true,
                ),
                c(
                    "transaction_mode",
                    "事务模式",
                    "选择执行查询的事务策略。",
                    "自动提交",
                    &["自动提交", "手动提交", "只读"],
                ),
            ],
        )],
        "database.query-execution.params" => vec![sec(
            "用户参数",
            "配置 SQL 查询中的命名参数。",
            vec![
                t(
                    "pattern",
                    "参数前缀",
                    "识别查询参数的表达式。",
                    ":param",
                    ":param",
                    true,
                ),
                b(
                    "prompt",
                    "执行前询问参数值",
                    "运行带参数的查询时弹出输入框。",
                    true,
                ),
            ],
        )],
        "database.explorer" => vec![sec(
            "数据库资源管理器",
            "配置数据源与模式树的显示。",
            vec![
                b(
                    "show_system_schemas",
                    "显示系统架构",
                    "在树中显示系统数据库。",
                    false,
                ),
                i(
                    "refresh_seconds",
                    "自动刷新间隔（秒）",
                    "范围 0–3600，0 表示关闭。",
                    0,
                    0,
                    3600,
                ),
                b(
                    "group_by_schema",
                    "按架构分组",
                    "按 schema 组织表与视图。",
                    true,
                ),
            ],
        )],
        "database.data-views" => vec![sec(
            "数据编辑器",
            "配置表数据查看与编辑。",
            vec![
                i("page_size", "每页行数", "范围 10–10000。", 200, 10, 10000),
                b("read_only", "只读模式", "禁止在表格中编辑数据。", false),
                b(
                    "confirm_updates",
                    "更新前确认",
                    "提交修改前弹出确认。",
                    true,
                ),
            ],
        )],
        "database.ai-tools" => vec![sec(
            "AI 数据库工具",
            "配置数据库相关的 AI 辅助功能。",
            vec![
                b(
                    "enabled",
                    "启用 AI 数据库工具",
                    "允许生成与解释 SQL。",
                    false,
                ),
                b(
                    "share_schema",
                    "共享架构信息",
                    "生成查询时发送表结构上下文。",
                    false,
                ),
            ],
        )],
        "database.query-files" => vec![sec(
            "查询文件和控制台",
            "配置 SQL 查询文件与数据源控制台。",
            vec![
                p(
                    "default_dir",
                    "默认目录",
                    "新建查询文件的保存目录。",
                    "queries",
                    "queries",
                    false,
                ),
                b(
                    "open_console",
                    "打开唯一控制台",
                    "为数据源复用同一个控制台标签。",
                    true,
                ),
                t(
                    "delimiter",
                    "语句分隔符",
                    "多条语句之间的分隔符。",
                    ";",
                    ";",
                    true,
                ),
            ],
        )],
        "database.other" => vec![sec(
            "其他",
            "数据库工具的杂项设置。",
            vec![
                b(
                    "show_driver_notifications",
                    "显示驱动通知",
                    "驱动缺失或版本过低时提示。",
                    true,
                ),
                i(
                    "connection_timeout",
                    "连接超时（秒）",
                    "范围 1–120。",
                    15,
                    1,
                    120,
                ),
            ],
        )],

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

        _ => fallback_spec(id, title, parent, root),
    }
}

fn choice_target() -> OptionSpec {
    c(
        "target",
        "目标",
        "选择默认编译目标来源。",
        "自动",
        &["自动", "Host", "自定义目标"],
    )
}

fn air(options: Vec<OptionSpec>) -> Vec<SectionSpec> {
    vec![sec(
        "Air 智能体",
        "配置 Air 智能体的相关行为与存储。",
        options,
    )]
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
