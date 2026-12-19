use std::cell::RefCell;
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::TestAppContext;

use super::*;
use crate::tasks::{CancelToken, TaskError, TaskService};
use crate::test_support::gpui_runtime as test_rt;

fn shell_config(script: &str) -> ProcessConfig {
    #[cfg(windows)]
    {
        ProcessConfig::new("cmd").with_args(["/C", script])
    }
    #[cfg(not(windows))]
    {
        ProcessConfig::new("sh").with_args(["-c", script])
    }
}

fn long_running_config() -> ProcessConfig {
    #[cfg(windows)]
    {
        ProcessConfig::new("ping")
            .with_args(["-n", "30", "127.0.0.1"])
            .with_stdout(ProcessStdio::Null)
            .with_stderr(ProcessStdio::Null)
    }
    #[cfg(not(windows))]
    {
        ProcessConfig::new("sleep").with_args(["30"])
    }
}

#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
    use std::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn GetExitCodeProcess(process: *mut c_void, exit_code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

#[cfg(unix)]
fn process_is_alive(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    unsafe { kill(pid as i32, 0) == 0 }
}

#[cfg(not(any(windows, unix)))]
fn process_is_alive(_pid: u32) -> bool {
    false
}

fn collect_events(
    cx: &mut TestAppContext,
    mut events: ProcessEventStream,
) -> (Rc<RefCell<Vec<ProcessEvent>>>, gpui_kit::Task<()>) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let task = cx.update(|cx| {
        cx.foreground_executor().spawn(async move {
            while let Some(event) = events.next().await {
                let done = matches!(event, ProcessEvent::Exited { .. });
                sink.borrow_mut().push(event);
                if done {
                    break;
                }
            }
        })
    });
    (log, task)
}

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
fn process_service_streams_lines_env_cwd_and_exit_code(cx: &mut TestAppContext) {
    let temp =
        std::env::temp_dir().join(format!("keyide-process-service-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&temp).expect("建临时目录");
    #[cfg(windows)]
    let script = "echo out-%KEYIDE_PROCESS_TEST% & echo %CD% & echo err-line 1>&2 & exit /b 3";
    #[cfg(not(windows))]
    let script = "echo out-$KEYIDE_PROCESS_TEST; pwd; echo err-line 1>&2; exit 3";
    let config = shell_config(script)
        .with_env([("KEYIDE_PROCESS_TEST", "42")])
        .with_working_directory(temp.clone());
    let (handle, events) = cx.update(|cx| {
        let launch = ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &config,
            )
            .expect("启动进程");
        (launch.handle, launch.events)
    });
    let (log, task) = collect_events(cx, events);
    cx.run_until_parked();
    let lines = log.borrow().clone();
    assert!(
        lines.iter().any(|event| matches!(
            event,
            ProcessEvent::Stdout(line) if line.trim() == "out-42"
        )),
        "stdout 行与环境变量应生效：{lines:?}"
    );
    let dir_name = temp
        .file_name()
        .expect("临时目录名")
        .to_string_lossy()
        .into_owned();
    assert!(
        lines.iter().any(|event| matches!(
            event,
            ProcessEvent::Stdout(line) if line.contains(&dir_name)
        )),
        "工作目录应生效（应包含 {dir_name}）：{lines:?}"
    );
    assert!(
        lines.iter().any(|event| matches!(
            event,
            ProcessEvent::Stderr(line) if line.trim() == "err-line"
        )),
        "stderr 行应进入事件流：{lines:?}"
    );
    assert!(
        lines.iter().any(|event| matches!(
            event,
            ProcessEvent::Exited {
                code: Some(3),
                reason: ProcessExitReason::Exited
            }
        )),
        "退出码与退出原因应进入 Exited 事件：{lines:?}"
    );
    assert_eq!(
        handle.wait_timeout(Duration::from_secs(1)).map(|e| e.code),
        Some(Some(3))
    );
    drop(task);
    let _ = std::fs::remove_dir_all(&temp);
}

#[gpui_kit::test]
fn process_service_raw_pipes_round_trip_for_protocol_adapters(cx: &mut TestAppContext) {
    #[cfg(windows)]
    let config = ProcessConfig::new("cmd")
        .with_args(["/C", "findstr . & echo raw-err 1>&2"])
        .with_stdin(ProcessStdio::Piped)
        .with_line_events(false);
    #[cfg(not(windows))]
    let config = ProcessConfig::new("sh")
        .with_args(["-c", "cat; echo raw-err 1>&2"])
        .with_stdin(ProcessStdio::Piped)
        .with_line_events(false);
    let (handle, stdout, stderr) = cx.update(|cx| {
        let mut launch = ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &config,
            )
            .expect("启动原始管道进程");
        let mut stdin = launch.io.stdin.take().expect("stdin 管道");
        stdin.write_all(b"raw-hello\n").expect("写入 raw stdin");
        drop(stdin);
        (
            launch.handle,
            launch.io.stdout.take(),
            launch.io.stderr.take(),
        )
    });
    let mut output = String::new();
    stdout
        .expect("stdout 管道")
        .read_to_string(&mut output)
        .expect("读取 raw stdout");
    let mut errors = String::new();
    stderr
        .expect("stderr 管道")
        .read_to_string(&mut errors)
        .expect("读取 raw stderr");
    cx.run_until_parked();
    assert!(
        output.trim().contains("raw-hello"),
        "raw stdout: {output:?}"
    );
    assert!(errors.contains("raw-err"), "raw stderr: {errors:?}");
    let exit = handle
        .wait_timeout(Duration::from_secs(2))
        .expect("进程应退出");
    assert_eq!(exit.code, Some(0));
    assert_eq!(exit.reason, ProcessExitReason::Exited);
}

#[gpui_kit::test]
fn process_service_stop_kill_and_timeout_report_exit_reasons(cx: &mut TestAppContext) {
    let stopped_handle = cx.update(|cx| {
        ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &long_running_config(),
            )
            .expect("启动长进程")
            .handle
    });
    assert!(stopped_handle.stop());
    cx.run_until_parked();
    assert_eq!(
        stopped_handle
            .wait_timeout(Duration::from_secs(2))
            .expect("stop 后退出")
            .reason,
        ProcessExitReason::Stopped
    );

    let killed_handle = cx.update(|cx| {
        ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &long_running_config(),
            )
            .expect("启动长进程")
            .handle
    });
    assert!(killed_handle.kill());
    cx.run_until_parked();
    assert_eq!(
        killed_handle
            .wait_timeout(Duration::from_secs(2))
            .expect("kill 后退出")
            .reason,
        ProcessExitReason::Killed
    );

    let timeout_config = long_running_config().with_timeout(Duration::from_millis(50));
    let timeout_handle = cx.update(|cx| {
        ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &timeout_config,
            )
            .expect("启动超时进程")
            .handle
    });
    std::thread::sleep(Duration::from_millis(120));
    cx.run_until_parked();
    let exit = timeout_handle
        .wait_timeout(Duration::from_secs(2))
        .expect("超时后退出");
    assert_eq!(exit.reason, ProcessExitReason::Timeout);
}

#[gpui_kit::test]
fn process_service_cancel_token_terminates_running_process(cx: &mut TestAppContext) {
    let cancel = CancelToken::new();
    let (handle, events) = cx.update(|cx| {
        let launch = ProcessService::new()
            .spawn_with_cancel(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &long_running_config(),
                &cancel,
            )
            .expect("启动可取消进程");
        (launch.handle, launch.events)
    });
    let (log, task) = collect_events(cx, events);
    cancel.cancel();
    cx.run_until_parked();
    let exit = handle
        .wait_timeout(Duration::from_secs(2))
        .expect("取消后进程应退出");
    assert_eq!(exit.reason, ProcessExitReason::Cancelled);
    let events = log.borrow().clone();
    assert!(
        events.iter().any(|event| matches!(
            event,
            ProcessEvent::Exited {
                reason: ProcessExitReason::Cancelled,
                ..
            }
        )),
        "取消应产生 Cancelled 退出事件：{events:?}"
    );
    drop(task);

    let pre_cancelled = CancelToken::new();
    pre_cancelled.cancel();
    let result = cx.update(|cx| {
        ProcessService::new()
            .spawn_with_cancel(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &long_running_config(),
                &pre_cancelled,
            )
            .map(|_| ())
    });
    assert_eq!(result, Err(ProcessError::Cancelled));
}

#[test]
fn process_service_run_capture_returns_output_and_handles_cancel_and_missing() {
    #[cfg(windows)]
    let config = shell_config("echo captured & echo capture-err 1>&2 & exit /b 2");
    #[cfg(not(windows))]
    let config = shell_config("echo captured; echo capture-err 1>&2; exit 2");
    let output = ProcessService::new()
        .run_capture(&config, &CancelToken::new())
        .expect("阻塞捕获");
    assert!(!output.success());
    assert_eq!(output.code, Some(2));
    assert_eq!(output.reason, ProcessExitReason::Exited);
    assert!(output.stdout.contains("captured"));
    assert!(output.stderr.contains("capture-err"));

    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        ProcessService::new().run_capture(&config, &cancelled),
        Err(ProcessError::Cancelled)
    );

    let missing = ProcessConfig::new("keyide-definitely-missing-process-service-program");
    assert!(matches!(
        ProcessService::new().run_capture(&missing, &CancelToken::new()),
        Err(ProcessError::NotFound { .. })
    ));
}

#[test]
fn process_service_run_capture_kills_process_on_mid_run_cancel_and_timeout() {
    let cancel = CancelToken::new();
    let thread_cancel = cancel.clone();
    let waiter = std::thread::spawn(move || {
        ProcessService::new().run_capture(&long_running_config(), &thread_cancel)
    });
    std::thread::sleep(Duration::from_millis(100));
    cancel.cancel();
    assert_eq!(
        waiter.join().expect("等待捕获线程"),
        Err(ProcessError::Cancelled)
    );

    let timeout_config = long_running_config().with_timeout(Duration::from_millis(80));
    let started = Instant::now();
    let output = ProcessService::new()
        .run_capture(&timeout_config, &CancelToken::new())
        .expect("超时返回捕获结果");
    assert_eq!(output.reason, ProcessExitReason::Timeout);
    assert!(!output.success());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "超时应及时终止进程，实际耗时 {:?}",
        started.elapsed()
    );
}

#[gpui_kit::test]
fn process_service_streams_large_output_in_order_before_exit(cx: &mut TestAppContext) {
    #[cfg(windows)]
    let script = "for /L %i in (1,1,200) do @echo line-%i";
    #[cfg(not(windows))]
    let script = "i=1; while [ $i -le 200 ]; do echo line-$i; i=$((i+1)); done";
    let (handle, events) = cx.update(|cx| {
        let launch = ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &shell_config(script),
            )
            .expect("启动大输出进程");
        (launch.handle, launch.events)
    });
    let (log, task) = collect_events(cx, events);
    cx.run_until_parked();
    let exit = handle
        .wait_timeout(Duration::from_secs(5))
        .expect("大输出进程应退出");
    assert_eq!(exit.code, Some(0));
    cx.run_until_parked();
    let events = log.borrow().clone();
    assert!(
        matches!(
            events.last(),
            Some(ProcessEvent::Exited { code: Some(0), .. })
        ),
        "Exited 应为最后一个事件：{:?}",
        events.last()
    );
    let stdout: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProcessEvent::Stdout(line) => Some(line.trim().to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(stdout.len(), 200, "应收到全部 200 行 stdout");
    assert_eq!(stdout.first().map(String::as_str), Some("line-1"));
    assert_eq!(stdout.last().map(String::as_str), Some("line-200"));
    drop(task);
}

#[gpui_kit::test]
fn dropping_process_handle_terminates_running_process(cx: &mut TestAppContext) {
    let handle = cx.update(|cx| {
        ProcessService::new()
            .spawn(
                &test_rt::dedicated_runtime(cx.background_executor()),
                &long_running_config(),
            )
            .expect("启动长进程")
            .handle
    });
    let pid = handle.pid();
    drop(handle);
    let deadline = Instant::now() + Duration::from_secs(2);
    while process_is_alive(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!process_is_alive(pid), "Handle Drop 应终止子进程 pid={pid}");
}

#[gpui_kit::test]
fn process_service_integrates_with_task_service_cancel_token(cx: &mut TestAppContext) {
    let service = TaskService::new();
    let handle = cx.update(|cx| {
        let executor = cx.background_executor().clone();
        service.spawn(
            &test_rt::runtime(cx),
            "长进程任务",
            move |cancel, _progress| {
                let executor = executor.clone();
                async move {
                    let _process = ProcessService::new()
                        .spawn_with_cancel(
                            &test_rt::dedicated_runtime(&executor),
                            &long_running_config(),
                            &cancel,
                        )
                        .map_err(|error| TaskError::Failed(error.to_string()))?;
                    cancel.cancel();
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                }
            },
        )
    });
    cx.run_until_parked();
    assert_eq!(handle.outcome(), Some(crate::tasks::TaskOutcome::Cancelled));
}

#[gpui_kit::test]
fn spawning_a_missing_program_reports_which_program_failed(cx: &mut gpui_kit::TestAppContext) {
    let executor = cx.update(|cx| cx.background_executor().clone());
    let config = RunConfiguration::new(
        "missing",
        "缺失程序",
        "keyide-definitely-missing-run-program",
    );
    match spawn_process(&test_rt::dedicated_runtime(&executor), &config) {
        Err(ProcessError::NotFound { program }) => {
            assert_eq!(program, "keyide-definitely-missing-run-program");
        }
        Err(ProcessError::Spawn { program, message }) => {
            assert_eq!(program, "keyide-definitely-missing-run-program");
            assert!(!message.is_empty());
        }
        Err(ProcessError::Cancelled) => panic!("未传取消令牌不该取消"),
        Ok(_) => panic!("缺失程序不该启动成功"),
    }
}
