use std::io::Write;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let _ = stdout_line(&format!("fixture-args={}", args.join("|")));
    let _ = stdout_line(&format!(
        "fixture-env={}",
        std::env::var("KEYIDE_SANDBOX_TEST").unwrap_or_default()
    ));
    let _ = stdout_line(&format!(
        "fixture-leak={}",
        std::env::var("KEYIDE_PARENT_SECRET").unwrap_or_default()
    ));
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--read" => {
                index += 1;
                let path = args.get(index).cloned().unwrap_or_default();
                let result = std::fs::read_to_string(&path)
                    .map(|text| format!("ok:{text}"))
                    .unwrap_or_else(|error| format!("err:{error}"));
                let _ = stdout_line(&format!("read={result}"));
            }
            "--write" => {
                index += 1;
                let path = args.get(index).cloned().unwrap_or_default();
                let result = std::fs::write(&path, b"written")
                    .map(|_| "ok".to_string())
                    .unwrap_or_else(|error| format!("err:{error}"));
                let _ = stdout_line(&format!("write={result}"));
            }
            "--child" => {
                let result = std::process::Command::new("cmd")
                    .args(["/C", "echo child-ok"])
                    .output()
                    .map(|output| format!("ok:{}", String::from_utf8_lossy(&output.stdout).trim()))
                    .unwrap_or_else(|error| format!("err:{error}"));
                let _ = stdout_line(&format!("child={result}"));
            }
            "--sleep-ms" => {
                index += 1;
                if let Some(ms) = args.get(index).and_then(|value| value.parse::<u64>().ok()) {
                    std::thread::sleep(Duration::from_millis(ms));
                }
            }
            "--exit" => {
                index += 1;
                if let Some(code) = args.get(index).and_then(|value| value.parse::<i32>().ok()) {
                    let _ = stdout_line("sandbox-ok");
                    std::process::exit(code);
                }
            }
            _ => {}
        }
        index += 1;
    }
    let _ = stdout_line("sandbox-ok");
}

fn stdout_line(text: &str) -> std::io::Result<()> {
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{text}")?;
    stdout.flush()
}
