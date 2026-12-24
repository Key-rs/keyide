//! 产品侧 i18n 装配：把内置 zh-CN/en-US 消息包合并进平台 `I18nService` 并纳入 EP 贡献。

use std::collections::BTreeMap;
use std::path::Path;

use keyide_platform::Application;
use keyide_platform::i18n::I18N_BUNDLE_EP;
use keyide_ui::api::kit::{App, SharedString};

const IDEA_BUNDLES: &[(&str, &str)] = &[
    (
        "messages.IdeBundle",
        include_str!("../resources/i18n/idea/IdeBundle.properties"),
    ),
    (
        "messages.ApplicationBundle",
        include_str!("../resources/i18n/idea/ApplicationBundle.properties"),
    ),
    (
        "messages.UIBundle",
        include_str!("../resources/i18n/idea/UIBundle.properties"),
    ),
    (
        "messages.PlatformEditorBundle",
        include_str!("../resources/i18n/idea/PlatformEditorBundle.properties"),
    ),
    (
        "messages.DiffBundle",
        include_str!("../resources/i18n/idea/DiffBundle.properties"),
    ),
    (
        "messages.XDebuggerBundle",
        include_str!("../resources/i18n/idea/XDebuggerBundle.properties"),
    ),
    (
        "messages.VcsBundle",
        include_str!("../resources/i18n/idea/VcsBundle.properties"),
    ),
];

/// English strings are imported from the Apache-2.0 IntelliJ Community sources.
pub(crate) fn community_bundles() -> Vec<keyide_platform::i18n::MessageBundle> {
    IDEA_BUNDLES
        .iter()
        .map(|(name, properties)| {
            keyide_platform::i18n::MessageBundle::with_bundle_messages(
                "en-US",
                name,
                parse_properties(properties),
            )
        })
        .collect()
}

/// Chinese translations here are keyide-authored; the separate JetBrains language-pack JAR is not bundled.
pub(crate) fn chinese_community_keys() -> Vec<keyide_platform::i18n::MessageBundle> {
    use keyide_platform::i18n::MessageBundle;
    let ide = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.IdeBundle",
        [
            ("file.encoding.option.global.encoding".into(), "全局编码".into()),
            ("file.encoding.option.project.encoding".into(), "项目编码".into()),
            ("file.encoding.option.path.column".into(), "路径".into()),
            ("file.encoding.option.encoding.column".into(), "编码".into()),
            ("file.encodings.not.configured".into(), "尚未配置文件编码".into()),
            (
                "encodings.dialog.caption".into(),
                concat!(
                    "选择文件或目录的路径，然后指定 {0} 使用的编码。<br>",
                    "未单独设置时，文件和目录沿用上级目录或项目的编码。<br>",
                    "JSP、HTML 和 XML 中声明的编码优先于这些设置。"
                )
                .into(),
            ),
            (
                "editbox.default.encoding.for.properties.files".into(),
                ".properties 文件的默认编码:".into(),
            ),
            (
                "checkbox.transparent.native.to.ascii.conversion".into(),
                "将非 ASCII 字符转义，编辑时仍显示原字符".into(),
            ),
            ("file.encoding.option.create.utf8.files".into(), "创建 UTF-8 文件:".into()),
            ("create.new.UT8.file.option.always".into(), "写入 BOM".into()),
            ("create.new.UT8.file.option.never".into(), "不写入 BOM".into()),
            (
                "create.new.UT8.file.option.only.under.windows".into(),
                "仅在 Windows 上写入 BOM".into(),
            ),
            (
                "file.encoding.option.warning.always".into(),
                "{0} 会在新建的 UTF-8 文件中写入 <a href=\"https://en.wikipedia.org/wiki/Byte_order_mark#UTF-8\">UTF-8 BOM</a>。".into(),
            ),
            (
                "file.encoding.option.warning.never".into(),
                "{0} 不会在新建的 UTF-8 文件中写入 <a href=\"https://en.wikipedia.org/wiki/Byte_order_mark#UTF-8\">UTF-8 BOM</a>。".into(),
            ),
            (
                "file.encoding.option.warning.windows.only".into(),
                "{0} 只会在 Windows 上新建的 UTF-8 文件中写入 <a href=\"https://en.wikipedia.org/wiki/Byte_order_mark#UTF-8\">UTF-8 BOM</a>。".into(),
            ),
            (
                "encoding.name.system.default".into(),
                "<系统默认: {0}>".into(),
            ),
            (
                "encoding.name.properties.default".into(),
                "<属性文件默认: {0}>".into(),
            ),
            (
                "ui.customization.select.auto.popup.by.chars.text".into(),
                "按空格、点号等上下文相关键可插入所选建议".into(),
            ),
            (
                "plugin.manager.search.all.plugins".into(),
                "搜索所有插件".into(),
            ),
            (
                "plugins.configurable.filter.plugins".into(),
                "筛选插件".into(),
            ),
            ("plugin.manager.tab.installed".into(), "已安装".into()),
            ("plugins.configurable.show.less".into(), "收起".into()),
            (
                "plugins.configurable.show.hidden.row".into(),
                "再显示 {0} 个".into(),
            ),
            ("accessibility.group.vision".into(), "视觉".into()),
            ("title.caret".into(), "光标".into()),
            ("title.code.structure".into(), "代码结构".into()),
            ("title.presentation".into(), "显示".into()),
            ("title.code.assistance".into(), "代码辅助".into()),
            (
                "checkbox.show.rendered.doc.comments".into(),
                "渲染文档注释".into(),
            ),
            (
                "checkbox.also.in.reader.mode".into(),
                "另见<a>阅读器模式</a>".into(),
            ),
            (
                "checkbox.show.editor.preview.popup".into(),
                "悬停在滚动条上时预览代码".into(),
            ),
            (
                "accessibility.group.screen.reader.mode".into(),
                "屏幕阅读器模式".into(),
            ),
            ("combobox.ide.scale.percent".into(), "缩放:".into()),
            (
                "combobox.ide.scale.comment.format".into(),
                "通过 {0} 或 {1} 进行更改。通过 {2} 设置为 100%".into(),
            ),
            ("ide.scale.reset.link".into(), "重置为默认".into()),
            (
                "checkbox.accessibility.contrast.scrollbars".into(),
                "使用对比度滚动条".into(),
            ),
            (
                "checkbox.support.screen.readers".into(),
                "支持屏幕阅读器".into(),
            ),
            (
                "support.screen.readers.comment".into(),
                "禁用鼠标悬停工具提示。启用声音信号。".into(),
            ),
            ("ide.restart.required.comment".into(), "需要重新启动".into()),
            ("sound.signals.group.title".into(), "声音信号".into()),
            ("sound.signal.group.events".into(), "事件".into()),
            (
                "notifications.configurable.announcing.checkbox".into(),
                "使用屏幕阅读器播报通知".into(),
            ),
            (
                "notifications.configurable.announcing.title".into(),
                "公告模式:".into(),
            ),
            (
                "notifications.configurable.announcing.value.not.interrupting".into(),
                "当前输出完成后".into(),
            ),
            (
                "notifications.configurable.announcing.value.interrupting".into(),
                "中断当前输出".into(),
            ),
            ("sound.signal.build.finished".into(), "构建已完成".into()),
            ("sound.signal.test.results".into(), "测试结果".into()),
            (
                "sound.signal.group.editor.gutter".into(),
                "编辑器装订区域".into(),
            ),
            ("sound.signal.group.folding".into(), "编辑器代码折叠".into()),
            ("sound.signal.error.line".into(), "当前行上的错误".into()),
            ("sound.signal.error.caret".into(), "文本光标下的错误".into()),
            ("sound.signal.warning.line".into(), "当前行上的警告".into()),
            (
                "sound.signal.warning.caret".into(),
                "文本光标下的警告".into(),
            ),
            (
                "sound.signal.folded.line".into(),
                "当前行上的折叠代码".into(),
            ),
            (
                "sound.signal.folded.caret".into(),
                "文本光标下的折叠代码".into(),
            ),
            ("sound.signal.progress".into(), "状态栏进度".into()),
        ],
    );
    let application = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.ApplicationBundle",
        [
            ("title.code.completion.popup".into(), "弹出窗口".into()),
            ("checkbox.caret.blinking.ms".into(), "光标闪烁间隔:".into()),
            ("checkbox.smooth.caret.blinking".into(), "平滑闪烁".into()),
            ("checkbox.use.block.caret".into(), "使用块状光标".into()),
            (
                "checkbox.use.full.line.height.caret".into(),
                "光标占满行高".into(),
            ),
            ("checkbox.use.animated.caret".into(), "平滑移动光标".into()),
            (
                "settings.editor.animated.caret.snappy".into(),
                "快速".into(),
            ),
            (
                "settings.editor.animated.caret.gliding".into(),
                "滑动".into(),
            ),
            ("checkbox.right.margin".into(), "显示右边距".into()),
            ("checkbox.show.line.numbers".into(), "显示行号".into()),
            ("line.numeration.type.absolute".into(), "绝对行号".into()),
            ("line.numeration.type.relative".into(), "相对行号".into()),
            ("line.numeration.type.hybrid".into(), "混合行号".into()),
            (
                "checkbox.show.method.separators".into(),
                "显示方法分隔线".into(),
            ),
            (
                "checkbox.show.indent.guides".into(),
                "显示缩进引导线".into(),
            ),
            (
                "checkbox.highlight.selection.occurrences".into(),
                "高亮显示所选文本的其他匹配项".into(),
            ),
            ("checkbox.use.rounded.corners".into(), "使用圆角高亮".into()),
            (
                "checkbox.end.highlighting.at.text.end".into(),
                "仅高亮至行末文本".into(),
            ),
            ("checkbox.show.whitespaces".into(), "显示空白字符".into()),
            (
                "checkbox.show.leading.whitespaces".into(),
                "行首空白".into(),
            ),
            ("checkbox.show.inner.whitespaces".into(), "行内空白".into()),
            (
                "checkbox.show.trailing.whitespaces".into(),
                "行尾空白".into(),
            ),
            (
                "checkbox.show.selection.whitespaces".into(),
                "选区内空白".into(),
            ),
            (
                "use.editor.font.for.inlays".into(),
                "嵌入提示使用编辑器字体".into(),
            ),
            (
                "checkbox.show.intention.bulb".into(),
                "显示意图操作灯泡".into(),
            ),
            (
                "checkbox.show.intention.preview".into(),
                "显示意图操作预览".into(),
            ),
            (
                "checkbox.show.gutter.icons".into(),
                "显示装订区域图标".into(),
            ),
            ("group.tab.appearance".into(), "外观".into()),
            ("group.tab.order".into(), "标签页顺序".into()),
            ("group.tab.opening.policy".into(), "打开策略".into()),
            ("group.tab.closing.policy".into(), "关闭策略".into()),
            ("combobox.editor.tab.placement".into(), "标签页位置".into()),
            ("combobox.tab.placement.top".into(), "顶部".into()),
            ("combobox.tab.placement.left".into(), "左侧".into()),
            ("combobox.tab.placement.bottom".into(), "底部".into()),
            ("combobox.tab.placement.right".into(), "右侧".into()),
            ("combobox.tab.placement.none".into(), "无".into()),
            ("tabs.close.button.placement".into(), "关闭按钮位置".into()),
            (
                "button.group.title.show.tabs.in".into(),
                "标签页排列:".into(),
            ),
            ("radio.one.row".into(), "单行，空间不足时:".into()),
            ("radio.scroll.tabs.panel".into(), "滚动标签栏".into()),
            ("radio.squeeze.tabs".into(), "压缩标签页".into()),
            ("radio.multiple.rows".into(), "多行".into()),
            (
                "checkbox.show.pinned.tabs.in.a.separate.row".into(),
                "固定标签页单独占一行".into(),
            ),
            (
                "checkbox.show.file.icon.in.editor.tabs".into(),
                "显示文件图标".into(),
            ),
            (
                "checkbox.show.file.extension.in.editor.tabs".into(),
                "显示文件扩展名".into(),
            ),
            (
                "checkbox.show.directory.for.non.unique.files".into(),
                "为同名文件显示所在目录".into(),
            ),
            (
                "checkbox.mark.modified.tabs".into(),
                "标记已修改的标签页".into(),
            ),
            (
                "checkbox.show.tabs.tooltips".into(),
                "悬停时显示完整路径".into(),
            ),
            (
                "checkbox.sort.tabs.alphabetically".into(),
                "按字母顺序排列标签页".into(),
            ),
            (
                "checkbox.open.new.tabs.at.the.end".into(),
                "在末尾打开新标签页".into(),
            ),
            ("checkbox.smart.tab.preview".into(), "启用预览标签页".into()),
            (
                "checkbox.smart.tab.preview.inline.help".into(),
                "复用预览标签页，显示在项目窗口单击选中的文件或调试时打开的文件。".into(),
            ),
            ("editbox.tab.limit".into(), "标签页上限:".into()),
            (
                "label.when.number.of.opened.editors.exceeds.tab.limit".into(),
                "标签页超过上限时:".into(),
            ),
            (
                "radio.close.non.modified.files.first".into(),
                "先关闭未修改的文件".into(),
            ),
            (
                "radio.close.less.frequently.used.files".into(),
                "关闭较少使用的文件".into(),
            ),
            (
                "label.when.closing.active.editor".into(),
                "关闭当前标签页后，切换到:".into(),
            ),
            (
                "radio.activate.left.neighbouring.tab".into(),
                "左侧标签页".into(),
            ),
            (
                "radio.activate.right.neighbouring.tab".into(),
                "右侧标签页".into(),
            ),
            (
                "radio.activate.most.recently.opened.tab".into(),
                "最近打开的标签页".into(),
            ),
            ("primary.font".into(), "字体:".into()),
            ("secondary.font".into(), "后备字体:".into()),
            ("editbox.font.size".into(), "字号:".into()),
            ("editbox.line.spacing".into(), "行距:".into()),
            ("editbox.letter.spacing".into(), "字距:".into()),
            ("use.ligatures".into(), "启用连字".into()),
            (
                "settings.editor.font.restored.defaults".into(),
                "恢复默认值".into(),
            ),
            (
                "settings.editor.font.typography.settings".into(),
                "字体排印设置".into(),
            ),
            (
                "settings.editor.font.main.weight".into(),
                "常规字重:".into(),
            ),
            (
                "settings.editor.font.bold.weight".into(),
                "粗体字重:".into(),
            ),
            ("settings.editor.font.none".into(), "无".into()),
            (
                "settings.editor.font.preview.hint".into(),
                "输入任意文字以预览".into(),
            ),
            (
                "comment.use.ligatures.with.reader.mode".into(),
                "另请参阅<a>阅读器模式</a>中的行距和连字设置".into(),
            ),
            (
                "completion.description".into(),
                "键入时在弹窗中显示代码静态分析提供的建议".into(),
            ),
            ("completion.option.match.case".into(), "区分大小写:".into()),
            (
                "completion.option.first.letter.only".into(),
                "仅首字母".into(),
            ),
            ("completion.option.all.letters".into(), "所有字母".into()),
            (
                "label.autocomplete.when.only.one.choice".into(),
                "仅有一个候选项时自动插入:".into(),
            ),
            ("checkbox.autocomplete.basic".into(), "基本补全".into()),
            (
                "checkbox.autocomplete.smart.type".into(),
                "类型匹配补全".into(),
            ),
            (
                "completion.option.sort.suggestions.alphabetically".into(),
                "按字母顺序排列建议".into(),
            ),
            ("editbox.auto.complete".into(), "键入时显示建议".into()),
            (
                "editbox.autopopup.javadoc.in".into(),
                "延迟显示文档弹窗:".into(),
            ),
            ("editbox.ms".into(), "毫秒".into()),
            (
                "completion.option.insert.parentheses".into(),
                "在适用时自动插入括号".into(),
            ),
            ("title.parameter.info".into(), "形参信息".into()),
            (
                "editbox.complete.with.parameters".into(),
                "补全时显示参数名称提示".into(),
            ),
            (
                "editbox.autopopup.in".into(),
                "延迟显示形参信息弹窗:".into(),
            ),
            (
                "checkbox.show.full.signatures".into(),
                "显示完整的方法签名".into(),
            ),
            ("search.advanced.settings".into(), "搜索高级设置".into()),
            (
                "search.advanced.settings.nothing.found".into(),
                "未找到结果".into(),
            ),
            (
                "checkbox.advanced.settings.modified".into(),
                "仅显示已修改的内容".into(),
            ),
            ("button.advanced.settings.reset".into(), "恢复默认值".into()),
            (
                "advanced.setting.ide.max.recent.files".into(),
                "最近文件的最大数量".into(),
            ),
            ("group.advanced.settings.ide".into(), "IDE".into()),
            (
                "advanced.setting.ide.tool.window.header.dnd".into(),
                "允许通过拖动标题移动工具窗口".into(),
            ),
            (
                "group.advanced.settings.tool.windows".into(),
                "工具窗口".into(),
            ),
        ],
    );
    let ui = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.UIBundle",
        [
            ("please.enter.a.number".into(), "请输入数字".into()),
            (
                "please.enter.a.number.from.0.to.1".into(),
                "请输入 {0} 到 {1} 的数字".into(),
            ),
            (
                "color.blindness.checkbox.text".into(),
                "针对红-绿色觉缺陷调整颜色".into(),
            ),
            (
                "color.blindness.checkbox.comment".into(),
                "需要重启。针对红色盲和绿色盲。".into(),
            ),
            ("color.blindness.link.to.help".into(), "运作方式".into()),
        ],
    );
    let diff = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.DiffBundle",
        [
            ("sound.signal.group.diff".into(), "差异视图".into()),
            ("sound.signal.diff.line.inserted".into(), "添加了行".into()),
            (
                "sound.signal.diff.line.deleted".into(),
                "上方删除了行".into(),
            ),
            ("sound.signal.diff.line.modified".into(), "更改了行".into()),
            ("sound.signal.diff.line.conflict".into(), "冲突".into()),
        ],
    );
    let debugger = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.XDebuggerBundle",
        [
            ("sound.signal.breakpoint.hit".into(), "断点提示".into()),
            (
                "sound.signal.breakpoint.line".into(),
                "当前行上的断点".into(),
            ),
        ],
    );
    let vcs = MessageBundle::with_bundle_messages(
        "zh-CN",
        "messages.VcsBundle",
        [
            ("sound.signal.vcs.gutter.inserted".into(), "添加了行".into()),
            (
                "sound.signal.vcs.gutter.deleted".into(),
                "上方删除了行".into(),
            ),
            ("sound.signal.vcs.gutter.modified".into(), "更改了行".into()),
        ],
    );
    vec![ide, application, ui, diff, debugger, vcs]
}

fn parse_properties(contents: &str) -> BTreeMap<String, String> {
    let mut logical = Vec::new();
    let mut current = String::new();
    for line in contents.lines() {
        let part = if current.is_empty() {
            line.to_string()
        } else {
            line.trim_start().to_string()
        };
        let slash_count = part.chars().rev().take_while(|ch| *ch == '\\').count();
        if slash_count % 2 == 1 {
            current.push_str(&part[..part.len() - 1]);
        } else {
            current.push_str(&part);
            logical.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        logical.push(current);
    }
    let mut messages = BTreeMap::new();
    for line in logical {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let mut escaped = false;
        let mut split = None;
        for (index, ch) in line.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '=' || ch == ':' || ch.is_whitespace() {
                split = Some(index);
                break;
            }
        }
        let Some(split) = split else {
            messages.insert(decode_property(line), String::new());
            continue;
        };
        let key = decode_property(&line[..split]);
        let mut value_start = split;
        while value_start < line.len() && line.as_bytes()[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if value_start < line.len() && matches!(line.as_bytes()[value_start], b'=' | b':') {
            value_start += 1;
        }
        while value_start < line.len() && line.as_bytes()[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        messages.insert(key, decode_property(&line[value_start..]));
    }
    messages
}

fn decode_property(input: &str) -> String {
    let mut chars = input.chars().peekable();
    let mut units = Vec::<u16>::with_capacity(input.len());
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            let mut buffer = [0u16; 2];
            units.extend_from_slice(ch.encode_utf16(&mut buffer));
            continue;
        }
        match chars.next() {
            Some('t') => units.push(b'\t' as u16),
            Some('n') => units.push(b'\n' as u16),
            Some('r') => units.push(b'\r' as u16),
            Some('f') => units.push(0x000c),
            Some('u') => {
                let mut code = 0u16;
                let mut valid = true;
                for _ in 0..4 {
                    if let Some(next) = chars.next().and_then(|next| next.to_digit(16)) {
                        code = (code << 4) | next as u16;
                    } else {
                        valid = false;
                        break;
                    }
                }
                if valid {
                    units.push(code);
                }
            }
            Some(escaped) => {
                let mut buffer = [0u16; 2];
                units.extend_from_slice(escaped.encode_utf16(&mut buffer));
            }
            None => units.push(b'\\' as u16),
        }
    }
    String::from_utf16_lossy(&units)
}

pub fn install(application: &Application) {
    let service = application.i18n();
    for bundle in crate::i18n_bundles() {
        service.merge_bundle(bundle);
    }
    for bundle in chinese_community_keys() {
        service.merge_bundle(bundle);
    }
    for bundle in community_bundles() {
        service.merge_bundle(bundle);
    }
    for entry in application.extensions().items(&I18N_BUNDLE_EP) {
        service.merge_bundle((*entry.value).clone());
    }
}

pub(crate) fn read_idea_locale(config_dir: &Path) -> Option<String> {
    let xml = std::fs::read_to_string(config_dir.join("options/ide.general.xml")).ok()?;
    let start = xml.find("<component name=\"LocalizationStateService\"")?;
    let end = start + xml[start..].find("</component>")?;
    let component = &xml[start..end];
    let option = component.find("<option name=\"selectedLocale\"")?;
    let tail = &component[option..];
    let value_start = tail.find("value=\"")? + "value=\"".len();
    let value_end = value_start + tail[value_start..].find('\"')?;
    match &tail[value_start..value_end] {
        "en" | "en-US" => Some("en-US".to_string()),
        "zh" | "zh-CN" => Some("zh-CN".to_string()),
        _ => None,
    }
}

/// The file is under keyide's own config directory, never the user's IDEA config directory.
pub(crate) fn save_idea_locale(config_dir: &Path, locale: &str) -> Result<(), String> {
    let idea_locale = match locale {
        "en-US" | "en" => "en",
        "zh-CN" | "zh" => "zh-CN",
        _ => return Err(format!("Unsupported IDEA locale: {locale}")),
    };
    let path = config_dir.join("options/ide.general.xml");
    let mut xml = match std::fs::read_to_string(&path) {
        Ok(xml) => xml,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "<application>\n</application>\n".to_string()
        }
        Err(error) => return Err(format!("Read IDEA-compatible locale settings: {error}")),
    };
    let option_xml = format!("<option name=\"selectedLocale\" value=\"{idea_locale}\" />");
    if let Some(start) = xml.find("<component name=\"LocalizationStateService\"") {
        let end = start
            + xml[start..]
                .find("</component>")
                .ok_or("Unclosed LocalizationStateService component")?;
        let component = &xml[start..end];
        if let Some(option_start) = component.find("<option name=\"selectedLocale\"") {
            let option_end = component[option_start..]
                .find("/>")
                .map(|offset| option_start + offset + 2)
                .ok_or("Unclosed selectedLocale option")?;
            xml.replace_range(start + option_start..start + option_end, &option_xml);
        } else {
            xml.insert_str(end, &option_xml);
        }
    } else {
        let end = xml
            .rfind("</application>")
            .ok_or("Missing IDEA application root")?;
        xml.insert_str(end, &format!("  <component name=\"LocalizationStateService\">\n    {option_xml}\n  </component>\n"));
    }
    let options = path.parent().ok_or("Invalid locale settings path")?;
    std::fs::create_dir_all(options)
        .map_err(|error| format!("Create options directory: {error}"))?;
    std::fs::write(&path, xml)
        .map_err(|error| format!("Write IDEA-compatible locale settings: {error}"))
}

pub fn tr(cx: &App, key: &str) -> SharedString {
    keyide_ui::api::host::current_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_parser_handles_escapes_unicode_and_continuations() {
        let messages = parse_properties(
            r"ascii\ key=it\u0027s\nready
continued=first\
  second
emoji=\uD83D\uDE80",
        );
        assert_eq!(
            messages.get("ascii key").map(String::as_str),
            Some("it's\nready")
        );
        assert_eq!(
            messages.get("continued").map(String::as_str),
            Some("firstsecond")
        );
        assert_eq!(messages.get("emoji").map(String::as_str), Some("🚀"));
    }
}
