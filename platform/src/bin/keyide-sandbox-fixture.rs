use std::io::Write;
use std::time::Duration;

use keyide_plugin_api::native_broker::{
    ErrorCode, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, Request, Response, read_frame, write_frame,
};

#[cfg(windows)]
use std::os::windows::io::FromRawHandle;

#[cfg(windows)]
struct BrokerClient {
    request: std::fs::File,
    response: std::fs::File,
}

#[cfg(windows)]
impl BrokerClient {
    fn from_env() -> Option<Self> {
        let request = std::env::var(keyide_plugin_api::native_broker::REQUEST_HANDLE_ENV)
            .ok()?
            .parse::<usize>()
            .ok()?;
        let response = std::env::var(keyide_plugin_api::native_broker::RESPONSE_HANDLE_ENV)
            .ok()?
            .parse::<usize>()
            .ok()?;
        Some(Self {
            request: unsafe { std::fs::File::from_raw_handle(request as _) },
            response: unsafe { std::fs::File::from_raw_handle(response as _) },
        })
    }

    fn exchange(&mut self, request: &Request) -> Option<Response> {
        write_frame(&mut self.request, request, MAX_REQUEST_BYTES).ok()?;
        read_frame(&mut self.response, MAX_RESPONSE_BYTES)
            .ok()
            .flatten()
    }
}

#[cfg(not(windows))]
struct BrokerClient;

#[cfg(not(windows))]
impl BrokerClient {
    fn from_env() -> Option<Self> {
        None
    }

    fn exchange(&mut self, _request: &Request) -> Option<Response> {
        None
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut broker = BrokerClient::from_env();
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
            "--broker-read" => {
                index += 1;
                let path = args.get(index).cloned().unwrap_or_default();
                let result = exchange(&mut broker, &Request::ReadFile { path });
                let _ = stdout_line(&format!("broker-read={result}"));
            }
            "--broker-http" => {
                index += 1;
                let url = args.get(index).cloned().unwrap_or_default();
                let result = exchange(&mut broker, &Request::HttpGet { url });
                let _ = stdout_line(&format!("broker-http={result}"));
            }
            "--broker-secret-get" => {
                index += 1;
                let key = args.get(index).cloned().unwrap_or_default();
                let result = exchange(&mut broker, &Request::GetSecret { key });
                let _ = stdout_line(&format!("broker-secret-get={result}"));
            }
            "--broker-secret-set" => {
                index += 1;
                let key = args.get(index).cloned().unwrap_or_default();
                index += 1;
                let value = args.get(index).cloned().unwrap_or_default();
                let result = exchange(&mut broker, &Request::SetSecret { key, value });
                let _ = stdout_line(&format!("broker-secret-set={result}"));
            }
            "--broker-secret-delete" => {
                index += 1;
                let key = args.get(index).cloned().unwrap_or_default();
                let result = exchange(&mut broker, &Request::DeleteSecret { key });
                let _ = stdout_line(&format!("broker-secret-delete={result}"));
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

fn exchange(client: &mut Option<BrokerClient>, request: &Request) -> String {
    let Some(client) = client.as_mut() else {
        return "err:no-broker".to_string();
    };
    match client.exchange(request) {
        Some(Response::Ok { value }) => match value {
            serde_json::Value::String(text) => format!("ok:{text}"),
            other => format!("ok:{other}"),
        },
        Some(Response::Error { code }) => format!("err:{}", error_code(code)),
        None => "err:protocol".to_string(),
    }
}

fn error_code(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::PermissionDenied => "permission-denied",
        ErrorCode::InvalidRequest => "invalid-request",
        ErrorCode::Unavailable => "unavailable",
        ErrorCode::LimitExceeded => "limit-exceeded",
        ErrorCode::Io => "io",
    }
}

fn stdout_line(text: &str) -> std::io::Result<()> {
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{text}")?;
    stdout.flush()
}
