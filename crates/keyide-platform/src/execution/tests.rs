use std::path::PathBuf;

use super::*;

#[test]
fn run_configuration_list_round_trips_and_resolves_active() {
    let list = RunConfigurationList {
        configurations: vec![
            RunConfiguration::new("run", "运行 demo", "python")
                .with_args(["-u", "main.py"])
                .with_working_directory("work")
                .with_env([("KEY", "VALUE")]),
            RunConfiguration::new("other", "其它", "cargo").with_args(["run"]),
        ],
        active: Some("other".into()),
    };
    assert_eq!(list.active_configuration().unwrap().id, "other");
    assert_eq!(
        list.find("run").unwrap().working_directory,
        Some(PathBuf::from("work"))
    );
    let json = serde_json::to_string(&list).expect("序列化");
    let parsed: RunConfigurationList = serde_json::from_str(&json).expect("反序列化");
    assert_eq!(parsed, list);
    let empty = RunConfigurationList::default();
    assert!(empty.active_configuration().is_none());
    let fallback = RunConfigurationList {
        configurations: list.configurations.clone(),
        active: Some("missing".into()),
    };
    assert_eq!(fallback.active_configuration().unwrap().id, "run");
}

#[test]
fn console_buffer_splits_chunks_caps_lines_and_snapshots_text() {
    let mut buffer = ConsoleBuffer::new(3);
    buffer.push_chunk(OutputStream::Stdout, "first\r\nsecond\n");
    buffer.push_line(OutputStream::Stderr, "err");
    assert_eq!(buffer.len(), 3);
    assert_eq!(
        buffer
            .lines()
            .iter()
            .map(|line| (line.stream, line.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (OutputStream::Stdout, "first"),
            (OutputStream::Stdout, "second"),
            (OutputStream::Stderr, "err"),
        ]
    );
    buffer.push_line(OutputStream::System, "fourth");
    assert_eq!(buffer.len(), 3);
    assert_eq!(buffer.text(), "second\nerr\nfourth");
    buffer.clear();
    assert!(buffer.is_empty());
}

#[gpui_kit::test]
fn spawning_a_missing_program_reports_which_program_failed(cx: &mut gpui_kit::TestAppContext) {
    let executor = cx.update(|cx| cx.background_executor().clone());
    let config = RunConfiguration::new(
        "missing",
        "缺失程序",
        "keyide-definitely-missing-run-program",
    );
    match spawn_process(&executor, &config) {
        Err(ProcessError::Spawn { program, message }) => {
            assert_eq!(program, "keyide-definitely-missing-run-program");
            assert!(!message.is_empty());
        }
        Ok(_) => panic!("缺失程序不该启动成功"),
    }
}
