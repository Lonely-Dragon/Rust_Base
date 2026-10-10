// activation.rs — 激活码体系：bind / unbind / query，对接激活 HTTP 服务。
// 移植自 txgxgj：MAC 绑定 + 剩余时长校验 + 409 冲突自动换绑。

use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use windows::Win32::NetworkManagement::IpHelper::{GetAdaptersInfo, IP_ADAPTER_INFO};

#[derive(Debug, Clone, Serialize)]
pub struct ActivationInfo {
    pub remaining: u32,
    pub mac: String,
}

/// 把剩余秒数格式化成「X天X小时X分」可读文本（界面展示用）。
#[allow(dead_code)]
pub fn format_remaining(seconds: u32) -> String {
    let days = seconds / 86400;
    let hours = (seconds % 86400) / 3600;
    let mins = (seconds % 3600) / 60;
    if days > 0 {
        format!("{days}天{hours}小时")
    } else if hours > 0 {
        format!("{hours}小时{mins}分")
    } else {
        format!("{mins}分钟")
    }
}

#[derive(Debug, Error)]
pub enum ActivationError {
    #[error("HTTP 状态 {0}")]
    Http(u16),
    #[error("网络错误：{0}")]
    Net(String),
    #[error("激活码为空")]
    Empty,
    #[error("无效激活码")]
    Invalid,
    #[error("已绑定到其他机器（409）")]
    Conflict409,
    #[error("MAC 读取失败：{0}")]
    Mac(String),
}

/// 激活服务地址：部署自己的激活后端后改这里
const BASE: &str = "http://134.175.64.76:18000";

/// Get the first non-loopback adapter's MAC as upper-case XX:XX:XX:XX:XX:XX.
pub fn get_mac() -> Result<String, ActivationError> {
    // First call to size the buffer.
    let mut buf_len: u32 = 0;
    let rc = unsafe { GetAdaptersInfo(None, &mut buf_len) };
    // ERROR_BUFFER_OVERFLOW = 111; we expect that.
    if rc != 0 && rc != 111 {
        return Err(ActivationError::Mac(format!("GetAdaptersInfo 探测失败 rc={rc}")));
    }
    if buf_len == 0 {
        return Err(ActivationError::Mac("未发现网卡".into()));
    }
    let mut buf = vec![0u8; buf_len as usize];
    let rc = unsafe { GetAdaptersInfo(Some(buf.as_mut_ptr() as *mut IP_ADAPTER_INFO), &mut buf_len) };
    if rc != 0 {
        return Err(ActivationError::Mac(format!("GetAdaptersInfo rc={rc}")));
    }
    // Walk the linked list; pick the first enabled adapter with a non-zero MAC.
    let mut cur = buf.as_ptr() as *const IP_ADAPTER_INFO;
    while !cur.is_null() {
        let info = unsafe { &*cur };
        if info.AddressLength == 6 {
            let mac_bytes: [u8; 6] = [
                info.Address[0], info.Address[1], info.Address[2],
                info.Address[3], info.Address[4], info.Address[5],
            ];
            if mac_bytes.iter().any(|b| *b != 0) {
                return Ok(mac_bytes
                    .iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(":"));
            }
        }
        cur = info.Next;
    }
    Err(ActivationError::Mac("未找到有效网卡 MAC".into()))
}

#[derive(Deserialize)]
struct RemainingResp {
    /// 服务端返回的数字秒数；`remaining` 字段是"0天20小时…"可读串，不能按数字解析。
    #[serde(rename = "remaining_seconds")]
    remaining: u32,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(8))
        .build()
}

/// 网络错误细节只写日志，对外文案不得包含 URL / IP 等敏感信息。
/// 请求耗时达到读超时（8s）仍无响应时归为「超时」，与「连接失败」区分，
/// 便于启动自动激活失败时给出明确的超时提醒。
fn net_err(e: ureq::Error, started: std::time::Instant) -> ActivationError {
    log::warn!("activation network error: {e}");
    if started.elapsed().as_secs() >= 8 {
        ActivationError::Net("网络连接超时，请检查网络后重试".into())
    } else {
        ActivationError::Net("网络连接失败，请检查网络后重试".into())
    }
}

pub fn bind(code: &str, mac: &str) -> Result<ActivationInfo, ActivationError> {
    if code.is_empty() {
        return Err(ActivationError::Empty);
    }
    let url = format!("{BASE}/tokens/{code}/bind");
    let body = serde_json::json!({ "mac": mac }).to_string();
    let started = std::time::Instant::now();
    let resp = agent()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body);
    match resp {
        Ok(r) => {
            let status = r.status();
            if (200..300).contains(&status) {
                query(code, mac)
            } else {
                Err(ActivationError::Http(status))
            }
        }
        Err(ureq::Error::Status(409, _)) => Err(ActivationError::Conflict409),
        Err(ureq::Error::Status(401, _)) | Err(ureq::Error::Status(403, _)) => Err(ActivationError::Invalid),
        Err(e) => Err(net_err(e, started)),
    }
}

pub fn unbind(code: &str) -> Result<(), ActivationError> {
    if code.is_empty() {
        return Err(ActivationError::Empty);
    }
    let url = format!("{BASE}/tokens/{code}/unbind");
    let started = std::time::Instant::now();
    match agent().post(&url).call() {
        Ok(r) => {
            let s = r.status();
            if (200..300).contains(&s) {
                Ok(())
            } else {
                Err(ActivationError::Http(s))
            }
        }
        Err(ureq::Error::Status(404, _)) => Ok(()), // already unbound
        Err(e) => Err(net_err(e, started)),
    }
}

pub fn query(code: &str, mac: &str) -> Result<ActivationInfo, ActivationError> {
    if code.is_empty() {
        return Err(ActivationError::Empty);
    }
    let url = format!("{BASE}/tokens/{code}/remaining");
    let started = std::time::Instant::now();
    match agent().get(&url).call() {
        Ok(r) => {
            let s = r.status();
            if !(200..300).contains(&s) {
                return Err(ActivationError::Http(s));
            }
            let parsed: RemainingResp = r
                .into_json()
                .map_err(|e| {
                    log::warn!("activation remaining JSON error: {e}");
                    ActivationError::Net("服务响应异常，请稍后重试".into())
                })?;
            Ok(ActivationInfo { remaining: parsed.remaining, mac: mac.to_string() })
        }
        Err(ureq::Error::Status(404, _)) => Err(ActivationError::Invalid),
        Err(e) => Err(net_err(e, started)),
    }
}

/// Bind with automatic 409 retry: if bind returns 409, unbind `prev_code` then retry once.
pub fn bind_with_retry(code: &str, mac: &str, prev_code: &str) -> Result<ActivationInfo, ActivationError> {
    match bind(code, mac) {
        Err(ActivationError::Conflict409) if !prev_code.is_empty() && prev_code != code => {
            // Best-effort unbind previous.
            let _ = unbind(prev_code);
            bind(code, mac)
        }
        other => other,
    }
}

// ---------- Tauri commands ----------

#[tauri::command]
pub fn activation_bind(code: String, prev_code: String) -> Result<ActivationInfo, String> {
    let mac = get_mac().map_err(|e| e.to_string())?;
    bind_with_retry(code.trim(), &mac, prev_code.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn activation_unbind(code: String) -> Result<(), String> {
    unbind(code.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn activation_query(code: String) -> Result<ActivationInfo, String> {
    let mac = get_mac().map_err(|e| e.to_string())?;
    query(code.trim(), &mac).map_err(|e| e.to_string())
}
