//! Generated from `.scratch/settings-spec/<page-id>.json` by
//! `.scratch/ui-parity-rework/_tools/gen_fixture_specs.py` (source-first settings specs).
//! Do not edit by hand; regenerate after updating fixtures.

use super::spec::SectionSpec;

pub fn fixture_spec(page_id: &str) -> Option<Vec<SectionSpec>> {
    match page_id {
        "backup-sync" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "config_button_enable",
                    label: "启用 Backup and Sync:",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "enable_sync_choose_data_provider_login_button",
                    label: "登录…",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "build.coverage" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用覆盖率",
                    help: "运行测试时收集覆盖率数据。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "report_dir",
                    label: "报告目录",
                    help: "覆盖率报告输出目录。",
                    kind: super::spec::OptionKind::Path {
                        default: "target/coverage",
                        placeholder: "target/coverage",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "include_tests",
                    label: "包含测试代码",
                    help: "在报告中包含测试文件。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "build.debugger.dap" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "adapter",
                    label: "适配器可执行文件",
                    help: "DAP 适配器命令。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 lldb-dap",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "args",
                    label: "启动参数",
                    help: "以空格分隔的适配器参数。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "--port 4711",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "timeout_seconds",
                    label: "启动超时（秒）",
                    help: "范围 1–120。",
                    kind: super::spec::OptionKind::Int {
                        default: 15,
                        min: 1,
                        max: 120,
                    },
                },
                super::spec::OptionSpec {
                    key: "log_level",
                    label: "日志级别",
                    help: "适配器日志详细程度。",
                    kind: super::spec::OptionKind::Choice {
                        default: "信息",
                        choices: &["错误", "警告", "信息", "调试"],
                    },
                },
            ],
        }]),
        "build.debugger.profiles" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "profile",
                    label: "默认配置",
                    help: "默认使用的调试配置名称。",
                    kind: super::spec::OptionKind::Text {
                        default: "default",
                        placeholder: "default",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "search_path",
                    label: "配置文件搜索路径",
                    help: "留空使用工程根目录。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 .idea/debug-profiles",
                        required: false,
                    },
                },
            ],
        }]),
        "build.debugger.server" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "host",
                    label: "监听地址",
                    help: "调试服务器绑定地址。",
                    kind: super::spec::OptionKind::Text {
                        default: "127.0.0.1",
                        placeholder: "127.0.0.1",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "port",
                    label: "监听端口",
                    help: "范围 1024–65535。",
                    kind: super::spec::OptionKind::Int {
                        default: 4711,
                        min: 1024,
                        max: 65535,
                    },
                },
                super::spec::OptionSpec {
                    key: "auto_start",
                    label: "调试前自动启动",
                    help: "启动调试会话时自动启动服务器。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "build.run-targets" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_target",
                    label: "默认运行目标",
                    help: "运行按钮使用的目标名。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 keyide",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "workdir",
                    label: "工作目录",
                    help: "留空使用构建输出目录。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 target/debug",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "build_before_run",
                    label: "运行前构建",
                    help: "启动前自动构建所选目标。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "data-editors" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "detect_delimiter",
                    label: "自动检测分隔符",
                    help: "打开 CSV 时自动解析分隔符。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "null_text",
                    label: "空值显示文本",
                    help: "在结果表格中代表 NULL 的文本。",
                    kind: super::spec::OptionKind::Text {
                        default: "NULL",
                        placeholder: "NULL",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "page_size",
                    label: "每页行数",
                    help: "范围 10–10000。",
                    kind: super::spec::OptionKind::Int {
                        default: 500,
                        min: 10,
                        max: 10000,
                    },
                },
            ],
        }]),
        "editor.code-style" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "language",
                    label: "语言",
                    help: "选择要配置的语言。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动",
                        choices: &["自动", "Rust", "C/C++", "Python", "JavaScript"],
                    },
                },
                super::spec::OptionSpec {
                    key: "indent_size",
                    label: "缩进大小",
                    help: "范围 1–16。",
                    kind: super::spec::OptionKind::Int {
                        default: 4,
                        min: 1,
                        max: 16,
                    },
                },
                super::spec::OptionSpec {
                    key: "use_tabs",
                    label: "使用制表符缩进",
                    help: "关闭则使用空格。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "detect_indent",
                    label: "自动检测缩进",
                    help: "打开文件时根据内容推断缩进。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code.completion" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "show_suggestions",
                    label: "自动弹出补全",
                    help: "输入时自动显示补全建议。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "case_sensitive",
                    label: "区分大小写",
                    help: "补全匹配区分大小写。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "delay_ms",
                    label: "弹出延迟（ms）",
                    help: "范围 0–1000。",
                    kind: super::spec::OptionKind::Int {
                        default: 100,
                        min: 0,
                        max: 1000,
                    },
                },
                super::spec::OptionSpec {
                    key: "insert_single_choice",
                    label: "单一候选自动插入",
                    help: "仅一个候选时按 Enter 自动插入。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "editor.code.folding" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enable_folding",
                    label: "启用代码折叠",
                    help: "显示可折叠区块。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "fold_imports",
                    label: "折叠导入",
                    help: "打开文件时折叠导入区块。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "fold_one_line",
                    label: "折叠单行区块",
                    help: "允许折叠单行注释/区块。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "show_folding_outline",
                    label: "显示折叠大纲",
                    help: "在结构视图中显示折叠。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code.mouse" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "change_font_size_with_wheel",
                    label: "Ctrl+滚轮更改字体大小",
                    help: "按住 Ctrl 滚动滚轮缩放字号。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "wheel_scrolls_tabs",
                    label: "滚轮切换标签页",
                    help: "用滚轮在标签页之间切换。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "drag_and_drop",
                    label: "启用拖放编辑",
                    help: "允许拖放文本移动选中内容。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code.postfix" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用后缀补全",
                    help: "输入 .if/.for 等后缀展开模板。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_suggestions",
                    label: "显示模板建议",
                    help: "自动显示后缀模板候选。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "expand_delay_ms",
                    label: "展开延迟（ms）",
                    help: "范围 0–1000。",
                    kind: super::spec::OptionKind::Int {
                        default: 0,
                        min: 0,
                        max: 1000,
                    },
                },
            ],
        }]),
        "editor.code.scrolling" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "smooth_scrolling",
                    label: "平滑滚动",
                    help: "启用滚动动画。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "vertical_offset",
                    label: "垂直偏移行数",
                    help: "范围 0–50。",
                    kind: super::spec::OptionKind::Int {
                        default: 0,
                        min: 0,
                        max: 50,
                    },
                },
                super::spec::OptionSpec {
                    key: "keep_caret_centered",
                    label: "保持光标居中",
                    help: "滚动时尽量保持光标垂直居中。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "editor.code.smart-keys" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "auto_insert_pair",
                    label: "自动插入成对括号",
                    help: "输入左括号时自动补全右括号。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "surround_selection",
                    label: "包围选区",
                    help: "输入括号时包围已选文本。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "smart_backspace",
                    label: "智能退格",
                    help: "删除空配对括号。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "auto_indent",
                    label: "自动缩进",
                    help: "回车时保持缩进。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code.soft-wraps" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "use_soft_wraps",
                    label: "编辑器中使用自动换行",
                    help: "长行在视口宽度处折行。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "soft_wrap_files",
                    label: "自动换行文件",
                    help: "匹配的文件自动启用换行。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "*.md;*.txt",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "wrap_at_whitespace",
                    label: "按空白换行",
                    help: "优先在空白处折行。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_wrap_marker",
                    label: "显示换行标记",
                    help: "在折行处显示箭头标记。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code.virtual-space" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "allow_after_line_end",
                    label: "允许光标在行尾后定位",
                    help: "可在行尾之后放置光标。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_at_file_bottom",
                    label: "文件底部显示虚拟空间",
                    help: "允许在文件末尾下方定位。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "bottom_lines",
                    label: "底部虚拟行数",
                    help: "范围 0–100。",
                    kind: super::spec::OptionKind::Int {
                        default: 3,
                        min: 0,
                        max: 100,
                    },
                },
            ],
        }]),
        "editor.colors" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "scheme",
                    label: "配色方案",
                    help: "选择内置方案。",
                    kind: super::spec::OptionKind::Choice {
                        default: "跟随主题",
                        choices: &["跟随主题", "Islands Dark", "ManyIslands Light", "高对比度"],
                    },
                },
                super::spec::OptionSpec {
                    key: "semantic_highlighting",
                    label: "启用语义高亮",
                    help: "根据符号语义着色。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "inherited",
                    label: "继承默认颜色",
                    help: "未指定颜色的元素使用默认方案。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.console-font" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "family",
                    label: "字体",
                    help: "系统字体名称，留空使用编辑器字体。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 JetBrains Mono",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "size",
                    label: "字号",
                    help: "范围 8–36。",
                    kind: super::spec::OptionKind::Int {
                        default: 13,
                        min: 8,
                        max: 36,
                    },
                },
                super::spec::OptionSpec {
                    key: "line_height",
                    label: "行高",
                    help: "范围 12–60。",
                    kind: super::spec::OptionKind::Int {
                        default: 18,
                        min: 12,
                        max: 60,
                    },
                },
            ],
        }]),
        "editor.copyright" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "template",
                    label: "版权模板",
                    help: "新建文件时插入的版权声明。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 Copyright 2026",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "prompt_update",
                    label: "更新时提示",
                    help: "修改现有版权头前请求确认。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.duplicates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "检测重复项",
                    help: "在编辑器中标记重复代码。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "min_tokens",
                    label: "最小 Token 数",
                    help: "范围 10–500。",
                    kind: super::spec::OptionKind::Int {
                        default: 40,
                        min: 10,
                        max: 500,
                    },
                },
            ],
        }]),
        "editor.emmet" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 Emmet",
                    help: "在支持的标记语言中展开缩写。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "html",
                    label: "在 HTML 中启用",
                    help: "仅在 HTML/XML 文件中启用。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "filters",
                    label: "默认过滤器",
                    help: "例如 `html,css`。",
                    kind: super::spec::OptionKind::Text {
                        default: "html",
                        placeholder: "html,css",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.encoding" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_encoding",
                    label: "默认编码",
                    help: "例如 UTF-8。",
                    kind: super::spec::OptionKind::Text {
                        default: "UTF-8",
                        placeholder: "UTF-8",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "detect",
                    label: "自动检测编码",
                    help: "根据文件内容推断编码。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "strip_bom",
                    label: "保存时移除 BOM",
                    help: "写入文件时去掉字节顺序标记。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "editor.file-types" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "extension",
                    label: "文件扩展名",
                    help: "以分号分隔，如 `rs;toml`。",
                    kind: super::spec::OptionKind::Text {
                        default: "rs",
                        placeholder: "例如 rs;toml",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "ignore_case",
                    label: "忽略大小写",
                    help: "扩展名匹配时不区分大小写。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "detect_by_content",
                    label: "按内容检测",
                    help: "根据文件头推断文件类型。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.general.breadcrumbs" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "show",
                    label: "显示路径导航",
                    help: "在编辑器中显示面包屑。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "placement",
                    label: "位置",
                    help: "选择路径导航放置的位置。",
                    kind: super::spec::OptionKind::Choice {
                        default: "顶部",
                        choices: &["顶部", "底部"],
                    },
                },
                super::spec::OptionSpec {
                    key: "show_members",
                    label: "显示方法与类",
                    help: "在面包屑中包含符号成员。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.general.console" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "buffer_lines",
                    label: "控制台缓冲行数",
                    help: "范围 100–100000。",
                    kind: super::spec::OptionKind::Int {
                        default: 2000,
                        min: 100,
                        max: 100000,
                    },
                },
                super::spec::OptionSpec {
                    key: "wrap",
                    label: "自动换行",
                    help: "长输出在控制台内换行。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "highlight_errors",
                    label: "高亮错误输出",
                    help: "将 stderr 错误行标红。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.general.import" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "auto_import",
                    label: "补全时自动导入",
                    help: "接受补全后插入 import。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "merge_imports",
                    label: "合并相同导入",
                    help: "合并来自同一模块的导入项。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "exclude",
                    label: "排除的包",
                    help: "以逗号分隔的包名前缀。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 java.awt, kotlinx.coroutines",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.general.sticky-lines" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用粘性行",
                    help: "滚动编辑器时显示粘性行。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_lines",
                    label: "最大粘性行数",
                    help: "范围 1–20。",
                    kind: super::spec::OptionKind::Int {
                        default: 5,
                        min: 1,
                        max: 20,
                    },
                },
                super::spec::OptionSpec {
                    key: "scope",
                    label: "显示范围",
                    help: "选择粘性行包含的语法结构。",
                    kind: super::spec::OptionKind::Choice {
                        default: "当前作用域与父级",
                        choices: &["仅当前作用域", "当前作用域与父级", "全部外层结构"],
                    },
                },
            ],
        }]),
        "editor.general.tabs.appearance" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "show_tabs",
                    label: "显示标签页",
                    help: "在编辑器中显示标签页。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "tab_placement",
                    label: "标签页位置",
                    help: "选择标签页排列位置。",
                    kind: super::spec::OptionKind::Choice {
                        default: "顶部",
                        choices: &["顶部", "底部", "左侧", "右侧"],
                    },
                },
                super::spec::OptionSpec {
                    key: "max_rows",
                    label: "最大显示行数",
                    help: "范围 1–5。",
                    kind: super::spec::OptionKind::Int {
                        default: 1,
                        min: 1,
                        max: 5,
                    },
                },
                super::spec::OptionSpec {
                    key: "show_close_button",
                    label: "显示关闭按钮",
                    help: "在标签页上显示关闭按钮。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.general.tabs.closing" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "close_last_with_project",
                    label: "关闭项目时关闭全部标签",
                    help: "关闭项目时一并关闭标签页。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "close_behavior",
                    label: "关闭未修改标签",
                    help: "未修改标签的关闭时机。",
                    kind: super::spec::OptionKind::Choice {
                        default: "立即",
                        choices: &["立即", "询问", "保留"],
                    },
                },
                super::spec::OptionSpec {
                    key: "confirm_close",
                    label: "关闭前确认",
                    help: "有未保存修改时提示确认。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.general.tabs.management" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "reuse_preview_tab",
                    label: "复用预览标签",
                    help: "单击打开文件时复用同一预览标签。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "tab_limit",
                    label: "标签页上限",
                    help: "范围 1–100；超过后自动关闭最旧标签。",
                    kind: super::spec::OptionKind::Int {
                        default: 10,
                        min: 1,
                        max: 100,
                    },
                },
                super::spec::OptionSpec {
                    key: "activate_on_open",
                    label: "打开时激活",
                    help: "打开文件后立即切换到该标签。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.grazi" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用语法和风格检查",
                    help: "检查注释与文档中的语法问题。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "ruleset",
                    label: "规则集",
                    help: "选择检查严格程度。",
                    kind: super::spec::OptionKind::Choice {
                        default: "默认",
                        choices: &["默认", "严格", "宽松"],
                    },
                },
                super::spec::OptionSpec {
                    key: "ignore_words",
                    label: "忽略词列表",
                    help: "以逗号分隔的单词。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 keyide, gpui",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.inlay-hints.cpp" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "parameter_hints",
                    label: "显示形参提示",
                    help: "调用处显示参数名提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "type_hints",
                    label: "显示类型提示",
                    help: "为 auto 等推断类型显示提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_length",
                    label: "提示最大长度",
                    help: "范围 5–120。",
                    kind: super::spec::OptionKind::Int {
                        default: 30,
                        min: 5,
                        max: 120,
                    },
                },
                super::spec::OptionSpec {
                    key: "padding",
                    label: "提示水平间距",
                    help: "范围 0–20。",
                    kind: super::spec::OptionKind::Int {
                        default: 5,
                        min: 0,
                        max: 20,
                    },
                },
            ],
        }]),
        "editor.inspections" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用代码检查",
                    help: "分析代码并报告问题。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "highlight_level",
                    label: "高亮级别",
                    help: "选择编辑器显示的问题级别。",
                    kind: super::spec::OptionKind::Choice {
                        default: "所有问题",
                        choices: &["无", "仅语法", "所有问题"],
                    },
                },
                super::spec::OptionSpec {
                    key: "on_the_fly",
                    label: "实时检查",
                    help: "编辑时在后台运行检查。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "profile",
                    label: "检查配置文件",
                    help: "留空使用工程默认配置。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 Default",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.intentions" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用意图操作",
                    help: "允许 Alt+Enter 打开意图菜单。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "auto_show",
                    label: "自动显示意图",
                    help: "光标位于可修复位置时显示提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "delay_ms",
                    label: "提示延迟（ms）",
                    help: "范围 0–2000。",
                    kind: super::spec::OptionKind::Int {
                        default: 300,
                        min: 0,
                        max: 2000,
                    },
                },
            ],
        }]),
        "editor.language-injection" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用语言注入",
                    help: "识别字符串中的 SQL/HTML/正则等语言。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_depth",
                    label: "最大嵌套深度",
                    help: "范围 1–10。",
                    kind: super::spec::OptionKind::Int {
                        default: 3,
                        min: 1,
                        max: 10,
                    },
                },
            ],
        }]),
        "editor.live-templates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用实时模板",
                    help: "输入缩写后可展开为代码模板。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "expand_key",
                    label: "展开按键",
                    help: "选择触发模板展开的按键。",
                    kind: super::spec::OptionKind::Choice {
                        default: "Tab",
                        choices: &["Tab", "Enter", "Space"],
                    },
                },
                super::spec::OptionSpec {
                    key: "surround",
                    label: "启用环绕模板",
                    help: "选中代码后可套用环绕模板。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.reader-mode" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "默认使用阅读器模式",
                    help: "打开文件时进入阅读排版。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "font",
                    label: "阅读字体",
                    help: "留空使用界面字体。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 Georgia",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "font_size",
                    label: "阅读字号",
                    help: "范围 10–32。",
                    kind: super::spec::OptionKind::Int {
                        default: 16,
                        min: 10,
                        max: 32,
                    },
                },
            ],
        }]),
        "editor.spelling" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用拼写检查",
                    help: "检查注释与字符串中的拼写。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "language",
                    label: "语言",
                    help: "选择拼写检查词典语言。",
                    kind: super::spec::OptionKind::Choice {
                        default: "美国英语",
                        choices: &["美国英语", "英国英语", "简体中文"],
                    },
                },
                super::spec::OptionSpec {
                    key: "dictionary",
                    label: "自定义词典",
                    help: "每行一个单词的词典文件。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 D:\\dict\\project.dic",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "max_file_size_kb",
                    label: "最大文件大小（KB）",
                    help: "超过该大小的文件跳过检查，范围 10–10240。",
                    kind: super::spec::OptionKind::Int {
                        default: 500,
                        min: 10,
                        max: 10240,
                    },
                },
            ],
        }]),
        "editor.templates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_template",
                    label: "默认模板",
                    help: "新建文件使用的初始内容。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 fn main() { }",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "show_tips",
                    label: "显示模板提示",
                    help: "新建文件时显示模板方案选择。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.textmate" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 TextMate 支持",
                    help: "加载 TextMate 语法与主题。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "bundle_path",
                    label: "捆绑包目录",
                    help: "留空使用内置目录。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 D:\\textmate-bundles",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.todo" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 TODO 检查",
                    help: "在 TODO 工具窗中列出匹配注释。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "patterns",
                    label: "模式列表",
                    help: "以逗号分隔的关键字。",
                    kind: super::spec::OptionKind::Text {
                        default: "TODO,FIXME,XXX",
                        placeholder: "TODO,FIXME",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "current_file_only",
                    label: "仅当前文件",
                    help: "TODO 工具窗只显示当前编辑器中的项。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "file-colors" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "settings_file_colors_enable_file_colors",
                    label: "启用文件颜色(&F)",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_file_colors_use_in_editor_tabs",
                    label: "在编辑器标签页中使用(&T)",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_file_colors_use_in_project_view",
                    label: "在项目视图中使用(&P)",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "language.default-xml-schemas" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用默认架构",
                    help: "加载内置默认 XML 架构。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "schema_mapping",
                    label: "架构映射",
                    help: "命名空间到架构路径的映射。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "namespace=path",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "auto_detect",
                    label: "自动检测架构",
                    help: "打开 XML 时自动匹配架构。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.html" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 HTML 支持",
                    help: "启用 HTML 标签补全与高亮。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "default_extension",
                    label: "默认扩展名",
                    help: "新建 HTML 文件使用的扩展名。",
                    kind: super::spec::OptionKind::Choice {
                        default: "html",
                        choices: &["html", "htm", "xhtml"],
                    },
                },
                super::spec::OptionSpec {
                    key: "tag_completion",
                    label: "自动闭合标签",
                    help: "输入开始标签时补全结束标签。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.json-schema" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "version",
                    label: "默认架构版本",
                    help: "选择缺省 JSON Schema 草案。",
                    kind: super::spec::OptionKind::Choice {
                        default: "Draft 7",
                        choices: &["Draft 7", "Draft 2019-09", "Draft 2020-12"],
                    },
                },
                super::spec::OptionSpec {
                    key: "validate",
                    label: "自动验证",
                    help: "编辑时根据 $schema 验证 JSON。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.json-schema.remote" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "catalog_url",
                    label: "架构目录 URL",
                    help: "远程 schema 目录地址。",
                    kind: super::spec::OptionKind::Text {
                        default: "https://www.schemastore.org/api/json/catalog.json",
                        placeholder: "https://...",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "auto_download",
                    label: "自动下载架构",
                    help: "打开 JSON 文件时按需下载。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "cache_hours",
                    label: "缓存时间（小时）",
                    help: "范围 1–720。",
                    kind: super::spec::OptionKind::Int {
                        default: 24,
                        min: 1,
                        max: 720,
                    },
                },
            ],
        }]),
        "language.json" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 JSON 支持",
                    help: "启用 JSON 语法检查。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "schema_validation",
                    label: "启用架构校验",
                    help: "按 JSON 架构验证文件。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "trailing_comma",
                    label: "尾随逗号",
                    help: "允许 JSON5 风格尾随逗号。",
                    kind: super::spec::OptionKind::Choice {
                        default: "禁止",
                        choices: &["禁止", "允许"],
                    },
                },
            ],
        }]),
        "language.markdown" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "preview",
                    label: "启用实时预览",
                    help: "在编辑器中并排显示渲染预览。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "line_breaks",
                    label: "换行方式",
                    help: "选择软换行处理方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "遵循 CommonMark",
                        choices: &["遵循 CommonMark", "始终换行"],
                    },
                },
                super::spec::OptionSpec {
                    key: "format_tables",
                    label: "格式化表格",
                    help: "保存时对齐表格列。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "language.mermaid" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用图表预览",
                    help: "渲染 Markdown 中的 Mermaid 代码块。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "theme",
                    label: "图表主题",
                    help: "选择图表配色主题。",
                    kind: super::spec::OptionKind::Choice {
                        default: "跟随 IDE",
                        choices: &["跟随 IDE", "暗色", "亮色", "中性"],
                    },
                },
                super::spec::OptionSpec {
                    key: "max_width",
                    label: "最大宽度（px）",
                    help: "范围 200–2000。",
                    kind: super::spec::OptionKind::Int {
                        default: 800,
                        min: 200,
                        max: 2000,
                    },
                },
            ],
        }]),
        "language.toml" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 TOML 支持",
                    help: "启用 TOML 语法高亮与补全。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "schema_validation",
                    label: "校验表结构",
                    help: "检查表与键定义冲突。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "line_ending",
                    label: "换行符",
                    help: "TOML 文件默认换行符。",
                    kind: super::spec::OptionKind::Choice {
                        default: "LF",
                        choices: &["LF", "CRLF"],
                    },
                },
            ],
        }]),
        "language.xml.catalog" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "use_catalog",
                    label: "使用 XML 目录",
                    help: "解析 XML 时参考目录映射。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "catalog_path",
                    label: "目录文件路径",
                    help: "本地 XML Catalog 路径。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "catalog.xml",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "prefer_public_id",
                    label: "优先 Public ID",
                    help: "匹配时优先使用 Public ID。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "language.xml" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 XML 支持",
                    help: "启用 XML 架构校验与格式化。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "wrap_column",
                    label: "格式化换行列",
                    help: "范围 40–400。",
                    kind: super::spec::OptionKind::Int {
                        default: 120,
                        min: 40,
                        max: 400,
                    },
                },
                super::spec::OptionSpec {
                    key: "tag_completion",
                    label: "自动闭合标签",
                    help: "输入开始标签时补全结束标签。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.yaml" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 YAML 支持",
                    help: "启用 YAML 语法检查与补全。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "schema_source",
                    label: "架构来源",
                    help: "选择 YAML 架构获取方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动",
                        choices: &["自动", "内置", "禁用"],
                    },
                },
                super::spec::OptionSpec {
                    key: "duplicate_keys",
                    label: "检测重复键",
                    help: "报告重复的映射键。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "notifications" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "popups",
                    label: "显示气泡通知",
                    help: "在 IDE 右上角显示通知气泡。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "timeout_seconds",
                    label: "气泡停留时间（秒）",
                    help: "范围 2–60。",
                    kind: super::spec::OptionKind::Int {
                        default: 8,
                        min: 2,
                        max: 60,
                    },
                },
                super::spec::OptionSpec {
                    key: "sound",
                    label: "播放提示音",
                    help: "重要通知到达时播放声音。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "silent_mode",
                    label: "静默模式",
                    help: "暂时隐藏所有非错误通知。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "path-variables" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "variables",
                    label: "路径变量列表",
                    help: "每行一个变量定义。",
                    kind: super::spec::OptionKind::Text {
                        default: "$PROJECT_DIR$=.",
                        placeholder: "$PROJECT_DIR$=.",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "resolve_symlinks",
                    label: "解析符号链接",
                    help: "解析变量时展开链接目标。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "ignore_case",
                    label: "忽略大小写",
                    help: "在 Windows 路径比较时忽略大小写。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "presentation-assistant" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "presentation_assistant_configurable_toggle",
                    label: "在弹出窗口中显示操作名称和快捷方式",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "presentation_assistant_configurable_keymap_additional",
                    label: "其他:",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "presentation_assistant_configurable_keymap_main",
                    label: "主:",
                    help: "",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "",
                        required: false,
                    },
                },
            ],
        }]),
        "quick-lists" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "show_recent",
                    label: "显示最近使用的项",
                    help: "在快速列表顶部显示最近项。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_recent",
                    label: "最近项数量",
                    help: "范围 1–50。",
                    kind: super::spec::OptionKind::Int {
                        default: 10,
                        min: 1,
                        max: 50,
                    },
                },
                super::spec::OptionSpec {
                    key: "popup_width",
                    label: "弹窗宽度（px）",
                    help: "范围 200–1200。",
                    kind: super::spec::OptionKind::Int {
                        default: 500,
                        min: 200,
                        max: 1200,
                    },
                },
            ],
        }]),
        "required-plugins" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "auto_install",
                    label: "自动安装必需插件",
                    help: "打开工程时安装缺失的必需插件。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "required_ids",
                    label: "必需插件 ID",
                    help: "以逗号分隔的插件标识。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 idea.plugin.a, idea.plugin.b",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "check_compatibility",
                    label: "检查版本兼容性",
                    help: "不兼容时阻止安装并提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "scopes" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "highlight",
                    label: "高亮作用域文件",
                    help: "在工程视图中显示作用域匹配。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "default_scope",
                    label: "默认作用域模式",
                    help: "文件通配符表达式。",
                    kind: super::spec::OptionKind::Text {
                        default: "project files",
                        placeholder: "src/**",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "max_files",
                    label: "最大匹配文件数",
                    help: "范围 100–100000。",
                    kind: super::spec::OptionKind::Int {
                        default: 5000,
                        min: 100,
                        max: 100000,
                    },
                },
            ],
        }]),
        "system-settings.certificates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "trust_custom",
                    label: "信任自定义证书",
                    help: "允许导入自签名证书。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "store_path",
                    label: "证书存储路径",
                    help: "留空使用系统证书库。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 C:\\certs\\ca.pem",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "check_revocation",
                    label: "检查证书吊销状态",
                    help: "连接时校验证书吊销列表。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "system-settings.date-format" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "date_format_override_system_date_and_time_format",
                    label: "重写系统日期和时间格式",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "date_format_24_hours",
                    label: "使用 24 小时时间",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "date_format_pretty",
                    label: "使用美化的格式",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "field_51",
                    label: "field_51",
                    help: "",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "",
                        required: false,
                    },
                },
            ],
        }]),
        "system-settings.elevation" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "confirm",
                    label: "提升前请求确认",
                    help: "执行需要提升的操作前弹出确认。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "allow_scripts",
                    label: "允许脚本请求提升",
                    help: "仅对受信任位置生效。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "timeout_seconds",
                    label: "提升请求超时（秒）",
                    help: "范围 5–600。",
                    kind: super::spec::OptionKind::Int {
                        default: 60,
                        min: 5,
                        max: 600,
                    },
                },
            ],
        }]),
        "system-settings.http-proxy" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "mode",
                    label: "代理模式",
                    help: "选择代理方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "无代理",
                        choices: &["无代理", "自动检测", "手动"],
                    },
                },
                super::spec::OptionSpec {
                    key: "host",
                    label: "主机",
                    help: "代理服务器地址。",
                    kind: super::spec::OptionKind::Text {
                        default: "localhost",
                        placeholder: "proxy.example.com",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "port",
                    label: "端口",
                    help: "范围 1–65535。",
                    kind: super::spec::OptionKind::Int {
                        default: 8080,
                        min: 1,
                        max: 65535,
                    },
                },
                super::spec::OptionSpec {
                    key: "auth",
                    label: "需要身份验证",
                    help: "使用凭据管理器中的代理用户名和密码。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "system-settings.language-region" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "combobox_language",
                    label: "语言:",
                    help: "",
                    kind: super::spec::OptionKind::Choice {
                        default: "combobox.language",
                        choices: &["combobox.language", "ide.restart.required.comment"],
                    },
                },
                super::spec::OptionSpec {
                    key: "combobox_region",
                    label: "区域:",
                    help: "",
                    kind: super::spec::OptionKind::Choice {
                        default: "combobox.region",
                        choices: &["combobox.region"],
                    },
                },
            ],
        }]),
        "system-settings.passwords" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "storage",
                    label: "保存方式",
                    help: "选择密码存储后端。",
                    kind: super::spec::OptionKind::Choice {
                        default: "系统密钥链",
                        choices: &["系统密钥链", "IDE 加密存储", "不保存"],
                    },
                },
                super::spec::OptionSpec {
                    key: "lock_minutes",
                    label: "空闲锁定时间（分钟）",
                    help: "范围 1–240。",
                    kind: super::spec::OptionKind::Int {
                        default: 30,
                        min: 1,
                        max: 240,
                    },
                },
                super::spec::OptionSpec {
                    key: "remember_session",
                    label: "会话期间记住密码",
                    help: "关闭窗口后清除内存中的密码。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "system-settings.privacy" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "usage_stats",
                    label: "发送匿名使用统计",
                    help: "默认关闭，不收集个人数据。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "crash_reports",
                    label: "发送崩溃报告",
                    help: "崩溃时附带堆栈与诊断信息。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "consent",
                    label: "数据共享级别",
                    help: "控制诊断数据范围。",
                    kind: super::spec::OptionKind::Choice {
                        default: "仅错误",
                        choices: &["不共享", "仅错误", "完整诊断"],
                    },
                },
            ],
        }]),
        "system-settings.trusted-hosts" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "hosts",
                    label: "受信任主机",
                    help: "以逗号分隔的主机名列表。",
                    kind: super::spec::OptionKind::Text {
                        default: "localhost,127.0.0.1",
                        placeholder: "localhost,192.168.1.10",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "require_https",
                    label: "强制 HTTPS",
                    help: "拒绝可信主机的明文连接。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "allow_self_signed",
                    label: "允许自签名证书",
                    help: "仅对列表内主机生效。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "system-settings.updates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "updates_settings_checkbox",
                    label: "检查 IDE 更新",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "updates_settings_checkbox_for",
                    label: "为之检查 IDE 更新:",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "updates_plugins_settings_checkbox",
                    label: "检查插件更新",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "updates_plugins_autoupdate_settings_checkbox",
                    label: "自动更新插件",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "updates_settings_show_editor",
                    label: "IDE 更新后在编辑器中显示新功能",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "tools.actions-on-save" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "optimize_imports",
                    label: "优化 import",
                    help: "保存时自动整理 import。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "reformat",
                    label: "重新格式化",
                    help: "保存时按代码样式格式化。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "run_actions",
                    label: "运行已配置动作",
                    help: "执行下方列出的保存时动作。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "actions",
                    label: "动作列表",
                    help: "以逗号分隔的动作 id。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 OptimizeImports, ReformatCode",
                        required: false,
                    },
                },
            ],
        }]),
        "tools.csv-formats" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "delimiter",
                    label: "分隔符",
                    help: "选择默认字段分隔符。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动检测",
                        choices: &["自动检测", "逗号", "分号", "制表符", "竖线"],
                    },
                },
                super::spec::OptionSpec {
                    key: "header",
                    label: "首行作为表头",
                    help: "将第一行视为列名。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "encoding",
                    label: "默认编码",
                    help: "CSV 文件编码。",
                    kind: super::spec::OptionKind::Text {
                        default: "UTF-8",
                        placeholder: "UTF-8",
                        required: true,
                    },
                },
            ],
        }]),
        "tools.diagrams" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用图表",
                    help: "在编辑器中渲染 Mermaid/PlantUML 图表。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "layout",
                    label: "布局方向",
                    help: "选择默认图表布局方向。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动",
                        choices: &["自动", "从上到下", "从左到右"],
                    },
                },
            ],
        }]),
        "tools.diff-merge" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "settings_go_to_the_next_file_after_reaching_last_change",
                    label: "到达上次更改后转到下一个文件",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_automatically_apply_non_conflicting_changes",
                    label: "自动应用不冲突的更改",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_automatically_resolve_imports_conflicts",
                    label: "自动解决 import 语句中的冲突",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_highlight_modified_lines_in_gutter",
                    label: "在装订区域中高亮显示修改的行",
                    help: "",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "settings_diffincludedinhistory_always",
                    label: "始终",
                    help: "",
                    kind: super::spec::OptionKind::Choice {
                        default: "settings.diffIncludedInHistory.always",
                        choices: &["settings.diffIncludedInHistory.always"],
                    },
                },
            ],
        }]),
        "tools.external-tools" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用外部工具",
                    help: "在工具菜单中显示外部工具。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "output",
                    label: "输出位置",
                    help: "选择外部工具输出显示方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "工具窗",
                        choices: &["工具窗", "终端", "不显示"],
                    },
                },
            ],
        }]),
        "tools.feature-suggester" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用功能建议",
                    help: "在提示中推荐相关功能。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_suggestions",
                    label: "最大建议数",
                    help: "范围 1–10。",
                    kind: super::spec::OptionKind::Int {
                        default: 3,
                        min: 1,
                        max: 10,
                    },
                },
            ],
        }]),
        "tools.features-trainer" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用学习提示",
                    help: "在编辑器中显示功能提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_on_startup",
                    label: "启动时显示每日提示",
                    help: "启动 IDE 时展示一条提示。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "tools.http-client" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "timeout_seconds",
                    label: "请求超时（秒）",
                    help: "范围 1–600。",
                    kind: super::spec::OptionKind::Int {
                        default: 60,
                        min: 1,
                        max: 600,
                    },
                },
                super::spec::OptionSpec {
                    key: "follow_redirects",
                    label: "跟随重定向",
                    help: "自动跟随 3xx 响应。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "save_cookies",
                    label: "保存 Cookie",
                    help: "在会话间保留响应 Cookie。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "environment",
                    label: "环境文件",
                    help: "留空使用工程根目录 http-client.env.json。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "http-client.env.json",
                        required: false,
                    },
                },
            ],
        }]),
        "tools.remote-external-tools" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用远程外部工具",
                    help: "允许远程 SSH 会话调用工具。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "ssh_config",
                    label: "SSH 配置",
                    help: "留空使用 ~/.ssh/config。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "~/.ssh/config",
                        required: false,
                    },
                },
            ],
        }]),
        "tools.rsync" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "executable",
                    label: "Rsync 可执行文件",
                    help: "留空使用 PATH 中的 rsync。",
                    kind: super::spec::OptionKind::Path {
                        default: "rsync",
                        placeholder: "rsync",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "args",
                    label: "参数",
                    help: "附加 rsync 参数。",
                    kind: super::spec::OptionKind::Text {
                        default: "-avz",
                        placeholder: "-avz --delete",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "dry_run",
                    label: "默认空运行",
                    help: "仅预览同步而不实际写入。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "tools.screen-forwarding" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用屏幕转发",
                    help: "允许远程会话查看本地屏幕。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "quality",
                    label: "画质",
                    help: "选择转发画质。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动",
                        choices: &["流畅", "自动", "高清"],
                    },
                },
            ],
        }]),
        "tools.ssh-agent-forwarding" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用代理转发",
                    help: "将本地 SSH 代理转发到远程主机。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "strict",
                    label: "严格模式",
                    help: "仅转发受信任主机的代理。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "tools.ssh-config" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "config_file",
                    label: "配置文件",
                    help: "留空使用 ~/.ssh/config。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "~/.ssh/config",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "parse_config",
                    label: "解析 ~/.ssh/config",
                    help: "从 SSH 配置读取主机列表。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "connect_timeout",
                    label: "连接超时（秒）",
                    help: "范围 1–120。",
                    kind: super::spec::OptionKind::Int {
                        default: 15,
                        min: 1,
                        max: 120,
                    },
                },
            ],
        }]),
        "tools.ssh-console" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "scrollback_lines",
                    label: "回滚行数",
                    help: "范围 100–100000。",
                    kind: super::spec::OptionKind::Int {
                        default: 2000,
                        min: 100,
                        max: 100000,
                    },
                },
                super::spec::OptionSpec {
                    key: "copy_on_select",
                    label: "选中即复制",
                    help: "鼠标选中文本时自动复制。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "encoding",
                    label: "编码",
                    help: "终端字符编码。",
                    kind: super::spec::OptionKind::Text {
                        default: "UTF-8",
                        placeholder: "UTF-8",
                        required: true,
                    },
                },
            ],
        }]),
        "tools.startup-tasks" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用启动任务",
                    help: "启动时运行下方列出的任务。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "tasks",
                    label: "任务列表",
                    help: "以逗号分隔的任务名，如 OpenLastProject。",
                    kind: super::spec::OptionKind::Text {
                        default: "OpenLastProject",
                        placeholder: "OpenLastProject",
                        required: false,
                    },
                },
            ],
        }]),
        "tools.terminal" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "shell",
                    label: "Shell 路径",
                    help: "留空使用系统默认 Shell。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 pwsh.exe",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "scrollback_lines",
                    label: "回滚行数",
                    help: "范围 100–100000。",
                    kind: super::spec::OptionKind::Int {
                        default: 2000,
                        min: 100,
                        max: 100000,
                    },
                },
                super::spec::OptionSpec {
                    key: "copy_on_select",
                    label: "选中即复制",
                    help: "鼠标选中文本时自动复制。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "cursor_shape",
                    label: "光标形状",
                    help: "选择终端光标样式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "块",
                        choices: &["块", "下划线", "竖线"],
                    },
                },
            ],
        }]),
        "tools.trusted-domains" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "domains",
                    label: "受信任域名",
                    help: "以逗号分隔的域名列表。",
                    kind: super::spec::OptionKind::Text {
                        default: "plugins.jetbrains.com",
                        placeholder: "plugins.jetbrains.com",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "allow_all_https",
                    label: "信任所有 HTTPS 域名",
                    help: "关闭后仅信任列表中的域名。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "tools.web-browsers" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用内置预览",
                    help: "在 IDE 中打开 HTML 预览。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "browser",
                    label: "默认浏览器",
                    help: "选择预览使用的浏览器。",
                    kind: super::spec::OptionKind::Choice {
                        default: "内置",
                        choices: &["内置", "系统默认", "自定义"],
                    },
                },
                super::spec::OptionSpec {
                    key: "reload_on_save",
                    label: "保存时刷新",
                    help: "保存 HTML/CSS 时自动刷新预览。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "tools.xpath" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用 XPath 查看器",
                    help: "在工具窗中求值 XPath。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "namespace_aware",
                    label: "启用命名空间",
                    help: "按文档命名空间解析表达式。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "trusted-locations" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "trust_on_open",
                    label: "启动时信任已打开工程",
                    help: "关闭后每次打开工程都需要确认。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "trusted_paths",
                    label: "受信任的路径列表",
                    help: "每行一个目录。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 D:\\Projects",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "disable_terminal_untrusted",
                    label: "未受信任时禁用终端",
                    help: "阻止在未受信任工程中执行命令。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "vcs.changelist" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "activate_on_focus",
                    label: "移动焦点时激活",
                    help: "光标进入文件时激活对应更改列表。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "allow_edit_inactive",
                    label: "允许编辑非活动列表",
                    help: "可直接修改非活动更改列表中的文件。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "vcs.commit" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "check_before_commit",
                    label: "提交前检查代码",
                    help: "提交前运行代码清理与检查。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "clear_message",
                    label: "提交后清空消息",
                    help: "提交成功后清空提交消息框。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "update_after_push",
                    label: "推送后更新项目",
                    help: "推送成功后自动执行更新。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "vcs.confirmation" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "delete",
                    label: "删除前确认",
                    help: "删除版本控制文件前请求确认。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "force_update",
                    label: "强制更新前确认",
                    help: "强制更新覆盖本地更改前请求确认。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "move",
                    label: "移动前确认",
                    help: "跨 VCS 移动文件前请求确认。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "vcs.file-status-colors" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "modified",
                    label: "已修改",
                    help: "十六进制颜色值。",
                    kind: super::spec::OptionKind::Text {
                        default: "#4E9D6C",
                        placeholder: "#4E9D6C",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "added",
                    label: "已添加",
                    help: "十六进制颜色值。",
                    kind: super::spec::OptionKind::Text {
                        default: "#4E9D6C",
                        placeholder: "#4E9D6C",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "ignored",
                    label: "已忽略",
                    help: "十六进制颜色值。",
                    kind: super::spec::OptionKind::Text {
                        default: "#73767C",
                        placeholder: "#73767C",
                        required: true,
                    },
                },
            ],
        }]),
        "vcs.git" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "executable",
                    label: "Git 可执行文件",
                    help: "留空使用 PATH 中的 git。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 C:\\Program Files\\Git\\cmd\\git.exe",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "update_before_push",
                    label: "推送前更新",
                    help: "推送前先拉取远程更改。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "push_tags",
                    label: "推送标签",
                    help: "推送分支时同时推送标签。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "vcs.github" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "accounts",
                    label: "管理帐户",
                    help: "以逗号分隔的 GitHub 帐户。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 octocat",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "sync_fork",
                    label: "同步 fork",
                    help: "在拉取请求前同步上游分支。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "auth",
                    label: "身份验证",
                    help: "选择 GitHub 认证方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "GitHub CLI",
                        choices: &["GitHub CLI", "令牌", "SSH"],
                    },
                },
            ],
        }]),
        "vcs.gitlab" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "url",
                    label: "GitLab 服务器 URL",
                    help: "GitLab 实例地址。",
                    kind: super::spec::OptionKind::Text {
                        default: "https://gitlab.com",
                        placeholder: "https://gitlab.com",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "remote",
                    label: "默认远程名称",
                    help: "合并请求使用的远程名。",
                    kind: super::spec::OptionKind::Text {
                        default: "origin",
                        placeholder: "origin",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "auth",
                    label: "身份验证",
                    help: "选择 GitLab 认证方式。",
                    kind: super::spec::OptionKind::Choice {
                        default: "令牌",
                        choices: &["令牌", "OAuth", "SSH"],
                    },
                },
            ],
        }]),
        "vcs.issue-navigation" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用问题导航",
                    help: "将提交消息中的问题编号转为链接。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "pattern",
                    label: "问题模式",
                    help: "匹配问题编号的正则表达式。",
                    kind: super::spec::OptionKind::Text {
                        default: "[A-Z]+-\\d+",
                        placeholder: "例如 [A-Z]+-\\d+",
                        required: true,
                    },
                },
            ],
        }]),
        "vcs.log" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "page_size",
                    label: "每页提交数",
                    help: "范围 10–1000。",
                    kind: super::spec::OptionKind::Int {
                        default: 100,
                        min: 10,
                        max: 1000,
                    },
                },
                super::spec::OptionSpec {
                    key: "show_timestamps",
                    label: "显示时间戳",
                    help: "在日志中显示提交时间。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_run_configs",
                    label: "显示运行配置变更",
                    help: "在日志中包含 .run 配置变更。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "vcs.mapping" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "mappings",
                    label: "映射列表",
                    help: "每行 `远程=本地`。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 /trunk=.",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "auto_detect",
                    label: "自动检测映射",
                    help: "根据工作副本推断映射关系。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "vcs.shelf" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "auto_shelve",
                    label: "删除前自动搁置",
                    help: "删除或更新前自动保存更改到 Shelf。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "keep_permissions",
                    label: "保留文件权限",
                    help: "恢复搁置文件时保留权限位。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        _ => None,
    }
}
