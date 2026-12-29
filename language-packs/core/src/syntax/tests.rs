use super::install_builtin_grammars;
use keyide_platform::language::{
    OutlineKind, SyntaxEngine, SyntaxError, SyntaxSnapshot, SyntaxSpan,
};

fn find_span<'a>(snapshot: &'a SyntaxSnapshot, pattern: &str) -> Option<&'a SyntaxSpan> {
    snapshot
        .highlights
        .iter()
        .find(|span| span.capture.starts_with(pattern))
}

#[test]
fn rust_code_gets_highlights_folds_and_outline() {
    install_builtin_grammars();
    let source = r#"// demo module
const DEFAULT_COORDINATE: i32 = 1;
static AXIS_COUNT: i32 = 2;

pub struct Point {
    x: i32,
    y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        let sum = x + y;
        Self { x, y }
    }

    pub fn distance(&self) -> f64 {
        let label = "hello";
        let _ = label;
        42.0
    }
}

fn main() {
    let point = Point::new(1, 2);
    println!("{:?}", point.distance());
}
"#;
    let snapshot = SyntaxEngine::parse("rust", source).expect("解析 Rust");
    assert!(!snapshot.has_error);
    assert_eq!(snapshot.language_id, "rust");

    assert!(find_span(&snapshot, "comment").is_some(), "应识别注释");
    assert!(find_span(&snapshot, "keyword").is_some(), "应识别关键字");
    assert!(find_span(&snapshot, "function").is_some(), "应识别函数名");
    assert!(find_span(&snapshot, "string").is_some(), "应识别字符串");
    assert!(
        find_span(&snapshot, "constant").is_some(),
        "应识别数字字面量"
    );
    assert!(find_span(&snapshot, "type").is_some(), "应识别类型名");

    // 片段有序、不重叠、不越界。
    let mut last_end = 0usize;
    for span in &snapshot.highlights {
        assert!(span.range.start >= last_end, "高亮片段重叠: {span:?}");
        assert!(span.range.end > span.range.start);
        assert!(span.range.end <= source.len());
        assert!(!span.capture.is_empty());
        last_end = span.range.end;
    }

    // 折叠：main 函数与 Point impl 都应有折叠区间。
    let main_line = source
        .lines()
        .position(|line| line.starts_with("fn main()"))
        .unwrap() as u32;
    let main_fold = snapshot
        .folds
        .iter()
        .find(|fold| fold.start_line == main_line)
        .expect("main 函数应可折叠");
    assert!(main_fold.end_line > main_line);

    // 大纲：struct Point、impl 内方法 new/distance、fn main。
    let names: Vec<&str> = snapshot
        .outline
        .iter()
        .map(|symbol| symbol.name.as_str())
        .collect();
    assert!(names.contains(&"Point"), "大纲缺 struct Point: {names:?}");
    assert!(names.contains(&"main"), "大纲缺 fn main: {names:?}");
    assert!(
        snapshot
            .outline
            .iter()
            .any(|s| s.name == "DEFAULT_COORDINATE" && s.kind == OutlineKind::Constant)
    );
    assert!(
        snapshot
            .outline
            .iter()
            .any(|s| s.name == "AXIS_COUNT" && s.kind == OutlineKind::Variable)
    );
    let point = snapshot.outline.iter().find(|s| s.name == "Point").unwrap();
    assert_eq!(point.kind, OutlineKind::Struct);
    let main = snapshot.outline.iter().find(|s| s.name == "main").unwrap();
    assert_eq!(main.kind, OutlineKind::Function);
    assert_eq!(main.selection_range.start.line, main_line);
    assert_eq!(main.selection_range.start.character, 3);
    // 展平行数不少于顶层符号数且深度有递增。
    let rows = snapshot.outline_rows();
    assert!(rows.len() >= snapshot.outline.len());
    assert!(rows.iter().any(|(_, symbol)| symbol.name == "new"));
    assert!(rows.iter().any(|(_, symbol)| symbol.name == "distance"));
}

#[test]
fn c_code_gets_highlights_folds_and_outline() {
    install_builtin_grammars();
    let source = r#"#include <stdio.h>

struct Point {
    int x;
    int y;
};

int add(int a, int b) {
    /* sum */
    return a + b;
}

int main(void) {
    struct Point p = {1, 2};
    printf("%d\n", add(p.x, p.y));
    return 0;
}
"#;
    let snapshot = SyntaxEngine::parse("c", source).expect("解析 C");
    assert!(!snapshot.has_error);
    assert!(
        snapshot
            .highlights
            .iter()
            .any(|span| span.capture == "keyword" && &source[span.range.clone()] == "#include"),
        "应识别 #include 预处理指令"
    );
    assert!(find_span(&snapshot, "type").is_some(), "应识别类型");
    assert!(find_span(&snapshot, "function").is_some(), "应识别函数");
    assert!(find_span(&snapshot, "comment").is_some(), "应识别注释");
    assert!(find_span(&snapshot, "number").is_some(), "应识别数字");

    let main_line = source
        .lines()
        .position(|line| line.starts_with("int main"))
        .unwrap() as u32;
    assert!(
        snapshot
            .folds
            .iter()
            .any(|fold| fold.start_line == main_line && fold.end_line > main_line),
        "main 函数应可折叠: {:?}",
        snapshot.folds
    );
    let names: Vec<&str> = snapshot
        .outline
        .iter()
        .map(|symbol| symbol.name.as_str())
        .collect();
    assert!(names.contains(&"Point"), "C 大纲缺 struct Point: {names:?}");
    assert!(names.contains(&"add"), "C 大纲缺 add: {names:?}");
    assert!(names.contains(&"main"), "C 大纲缺 main: {names:?}");
}

#[test]
fn cpp_code_gets_namespaces_classes_methods_and_folds() {
    install_builtin_grammars();
    let source = r#"#include <string>

namespace demo {

class Greeter {
public:
    std::string greet(const std::string& name) {
        return "hi " + name;
    }
};

int twice(int value) {
    return value * 2;
}

}
"#;
    let snapshot = SyntaxEngine::parse("cpp", source).expect("解析 C++");
    assert!(!snapshot.has_error);
    assert!(find_span(&snapshot, "keyword").is_some());
    assert!(find_span(&snapshot, "string").is_some());
    assert!(find_span(&snapshot, "type").is_some());

    let rows = snapshot.outline_rows();
    let names: Vec<&str> = rows
        .iter()
        .map(|(_, symbol)| symbol.name.as_str())
        .collect();
    assert!(names.contains(&"demo"), "C++ 大纲缺 namespace: {names:?}");
    assert!(names.contains(&"Greeter"), "C++ 大纲缺 class: {names:?}");
    assert!(names.contains(&"greet"), "C++ 大纲缺方法: {names:?}");
    assert!(names.contains(&"twice"), "C++ 大纲缺函数: {names:?}");
    assert!(
        rows.iter()
            .any(|(depth, symbol)| *depth >= 1 && symbol.name == "Greeter"),
        "class 应嵌在 namespace 下: {rows:?}"
    );
    assert!(
        snapshot
            .folds
            .iter()
            .any(|fold| fold.end_line > fold.start_line)
    );
}

#[test]
fn unsupported_language_reports_an_error_and_supports_is_explicit() {
    install_builtin_grammars();
    assert!(SyntaxEngine::supports("rust"));
    assert!(SyntaxEngine::supports("c"));
    assert!(SyntaxEngine::supports("cpp"));
    assert!(!SyntaxEngine::supports("text"));
    assert!(matches!(
        SyntaxEngine::parse("text", "hello"),
        Err(SyntaxError::UnsupportedLanguage(_))
    ));
}

#[test]
fn empty_and_broken_files_still_produce_a_snapshot() {
    install_builtin_grammars();
    let empty = SyntaxEngine::parse("rust", "").expect("空文件可解析");
    assert!(empty.highlights.is_empty());
    assert!(empty.folds.is_empty());
    assert!(empty.outline.is_empty());
    assert!(!empty.has_error);

    let broken = SyntaxEngine::parse("rust", "fn main( {\n    let x = ;\n").expect("错误恢复");
    assert!(broken.has_error, "残缺代码应标 has_error");
}

#[test]
fn outline_selection_columns_use_utf16_units() {
    install_builtin_grammars();
    let source = "// 中文注释\nfn 名字() {}\n";
    let snapshot = SyntaxEngine::parse("rust", source).expect("解析含中文 Rust");
    let symbol = snapshot
        .outline
        .iter()
        .find(|symbol| symbol.name == "名字")
        .expect("应以 UTF-8 读出中文标识符");
    assert_eq!(symbol.selection_range.start.line, 1);
    assert_eq!(symbol.selection_range.start.character, 3);
    assert_eq!(symbol.selection_range.end.character, 5);
}
