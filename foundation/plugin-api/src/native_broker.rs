//! `sandboxed_process` 宿主能力代理协议 v1。
//!
//! 每次启动由宿主向子进程交付两条匿名管道句柄，环境变量值是十进制句柄。
//! 子进程在每个方向写入/读取「4 字节小端长度 + UTF-8 JSON 帧」。协议只承载受约束的
//! 宿主能力；能力是否授予由宿主按清单权限逐请求裁决，未授予或越界返回错误码。

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// 协议版本（环境变量名与帧布局/枚举一起构成 v1 契约）。
pub const PROTOCOL_VERSION: u32 = 1;

/// 子进程写入请求的继承管道句柄（十进制）。
pub const REQUEST_HANDLE_ENV: &str = "KEYIDE_SANDBOX_BROKER_V1_REQUEST";
/// 子进程读取响应的继承管道句柄（十进制）。
pub const RESPONSE_HANDLE_ENV: &str = "KEYIDE_SANDBOX_BROKER_V1_RESPONSE";

/// 单条请求帧的最大 UTF-8 JSON 字节数。
pub const MAX_REQUEST_BYTES: usize = 128 * 1024;
/// 单条响应帧上限：1 MiB UTF-8 文件在 JSON 字符串中最多按 6 字节/字符展开。
pub const MAX_RESPONSE_BYTES: usize = 6 * 1024 * 1024 + 128;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    /// 读取工作区相对路径的普通 UTF-8 文件；宿主按 `filesystem` 只读约束裁决。
    ReadFile {
        path: String,
    },
    /// HTTPS GET；沙箱宿主禁止 HTTP 与重定向，按 `network.hosts` 约束裁决。
    HttpGet {
        url: String,
    },
    GetSecret {
        key: String,
    },
    SetSecret {
        key: String,
        value: String,
    },
    DeleteSecret {
        key: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    PermissionDenied,
    InvalidRequest,
    Unavailable,
    LimitExceeded,
    Io,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Response {
    Ok { value: serde_json::Value },
    Error { code: ErrorCode },
}

/// 读取一帧长度前缀 JSON。正常到达帧边界时返回 `Ok(None)`；长度在分配前检查。
pub fn read_frame<T: DeserializeOwned>(
    input: &mut impl Read,
    max_bytes: usize,
) -> io::Result<Option<T>> {
    let mut length = [0u8; 4];
    match input.read_exact(&mut length[..1]) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    input.read_exact(&mut length[1..])?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid broker frame length",
        ));
    }
    let mut bytes = vec![0u8; length];
    input.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// 写入一帧长度前缀 JSON；超过上限时在写出前拒绝。
pub fn write_frame<T: Serialize>(
    output: &mut impl Write,
    message: &T,
    max_bytes: usize,
) -> io::Result<()> {
    let data = serde_json::to_vec(message).map_err(io::Error::other)?;
    if data.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "broker frame exceeds limit",
        ));
    }
    let length = u32::try_from(data.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "broker frame exceeds u32"))?;
    output.write_all(&length.to_le_bytes())?;
    output.write_all(&data)?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frames_round_trip_and_reject_oversized_or_invalid_payloads() {
        let request = Request::ReadFile {
            path: "src/main.rs".into(),
        };
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &request, MAX_REQUEST_BYTES).unwrap();
        let mut cursor = Cursor::new(bytes.clone());
        assert_eq!(
            read_frame::<Request>(&mut cursor, MAX_REQUEST_BYTES).unwrap(),
            Some(request)
        );
        assert_eq!(
            read_frame::<Request>(&mut cursor, MAX_REQUEST_BYTES).unwrap(),
            None
        );

        let mut too_small = Cursor::new(bytes);
        let error = read_frame::<Request>(&mut too_small, 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        let mut zero = Cursor::new(vec![0u8; 4]);
        assert_eq!(
            read_frame::<Request>(&mut zero, MAX_REQUEST_BYTES)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        let mut invalid_json = Vec::new();
        write_frame(
            &mut invalid_json,
            &serde_json::json!({"type": "unknown"}),
            MAX_REQUEST_BYTES,
        )
        .unwrap();
        assert_eq!(
            read_frame::<Request>(&mut Cursor::new(invalid_json), MAX_REQUEST_BYTES)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}
