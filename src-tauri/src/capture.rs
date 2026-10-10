// capture.rs — 单帧截图（移植自 txgxgj）。
//
// 方式：
//   * Wgc              — Windows Graphics Capture（Win10 1803+），实现在 wgc.rs；
//                        任何一步失败都自动降级到 BitBlt。
//   * BitBltRenderFull — 目前与 BitBlt 同路（PrintWindow 路径待补）。
//   * BitBlt           — 经典 GetDC + BitBlt。
//
// 抓到的画面只在内存里流转（预览），Tauri 下以 PNG base64 通过 IPC 交给前端显示。

use base64::Engine;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
    GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::wgc;

/// 截图方式（恢复 txgxgj 原始三选项，不再固定 WGC）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureMethod {
    Wgc,
    BitBltRenderFull,
    BitBlt,
}

impl Default for CaptureMethod {
    fn default() -> Self {
        Self::Wgc
    }
}

impl CaptureMethod {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Wgc => "WGC — Windows Graphics Capture，失败自动降级",
            Self::BitBltRenderFull => "BitBlt_RenderFull — 目前与 BitBlt 同路",
            Self::BitBlt => "BitBlt — GetDC + BitBlt，兼容性最好",
        }
    }

    pub fn all() -> [CaptureMethod; 3] {
        [Self::Wgc, Self::BitBltRenderFull, Self::BitBlt]
    }
}

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("无可用窗口（请先在「选择窗口」里点一个窗口）")]
    NoWindow,
    #[error("WGC 失败：{0}")]
    Wgc(String),
    #[error("BitBlt 失败：{0}")]
    BitBlt(String),
}

/// 一帧客户区画面：BGRA 紧凑排列（每行 width × 4 字节）。
#[derive(Clone)]
pub struct CaptureFrame {
    pub bgra: Vec<u8>,
    pub width: i32,
    pub height: i32,
    /// 客户区左上角在屏幕上的位置（前台点击需要屏幕坐标）。
    pub client_origin: (i32, i32),
}

impl std::fmt::Debug for CaptureFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptureFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("client_origin", &self.client_origin)
            .field("bytes", &self.bgra.len())
            .finish()
    }
}

/// 按所选截图方式抓一帧目标窗口的客户区。
/// 每抓一帧都会写一条日志，排查「这一步看到的到底是哪一帧」只能靠它。
pub fn capture_client_frame(
    hwnd_opt: Option<isize>,
    method: CaptureMethod,
) -> Result<CaptureFrame, CaptureError> {
    let started = std::time::Instant::now();
    let method_name = format!("{method:?}");
    let hwnd = hwnd_opt.map(|value| HWND(value as *mut _));
    let frame = match method {
        CaptureMethod::Wgc => match wgc_client(hwnd) {
            Ok(frame) => Ok(frame),
            Err(error) => {
                log::warn!("WGC 抓帧失败，降级 BitBlt：{error}");
                bitblt_client(hwnd)
            }
        },
        CaptureMethod::BitBltRenderFull | CaptureMethod::BitBlt => bitblt_client(hwnd),
    };

    let window = hwnd_opt.unwrap_or(0);
    match &frame {
        Ok(frame) => log::info!(
            "截图 [{method_name}]：窗口 {window:#x} 客户区 {}×{}，屏幕原点 ({}, {})，耗时 {} ms（仅内存，未落盘）",
            frame.width,
            frame.height,
            frame.client_origin.0,
            frame.client_origin.1,
            started.elapsed().as_millis()
        ),
        Err(error) => log::warn!(
            "截图失败 [{method_name}]：窗口 {window:#x}，耗时 {} ms：{error}",
            started.elapsed().as_millis()
        ),
    }
    frame
}

// ---------- WGC ----------

fn wgc_client(hwnd: Option<HWND>) -> Result<CaptureFrame, CaptureError> {
    let Some(hwnd) = hwnd else {
        return Err(CaptureError::NoWindow);
    };
    if !wgc::is_supported() {
        return Err(CaptureError::Wgc("当前系统不支持 Windows Graphics Capture".into()));
    }

    let (width, height, client_origin) = client_metrics(hwnd);
    let (window_origin, _) = window_metrics(hwnd);
    let grab = wgc::grab_client(hwnd.0 as isize, width, height)
        .map_err(|error| CaptureError::Wgc(error.to_string()))?;

    // WGC 抓的是整扇窗口（含标题栏与边框），裁到客户区，让各截图方式口径一致：
    // 返回的坐标始终相对客户区，点击时再加上 client_origin。
    let (offset_x, offset_y) = (client_origin.0 - window_origin.0, client_origin.1 - window_origin.1);
    let fits = offset_x >= 0
        && offset_y >= 0
        && offset_x + width <= grab.width
        && offset_y + height <= grab.height;
    if !fits {
        log::warn!(
            "WGC 帧 {}×{} 与客户区（偏移 {offset_x},{offset_y}，{width}×{height}）不匹配，直接使用整帧",
            grab.width,
            grab.height
        );
        return Ok(CaptureFrame { bgra: grab.bgra, width: grab.width, height: grab.height, client_origin: window_origin });
    }

    let source_stride = (grab.width * 4) as usize;
    let row = (width * 4) as usize;
    let mut bgra = vec![0u8; row * height as usize];
    for y in 0..height as usize {
        let start = (offset_y as usize + y) * source_stride + offset_x as usize * 4;
        bgra[y * row..(y + 1) * row].copy_from_slice(&grab.bgra[start..start + row]);
    }

    Ok(CaptureFrame { bgra, width, height, client_origin })
}

// ---------- BitBlt ----------

fn client_metrics(hwnd: HWND) -> (i32, i32, (i32, i32)) {
    unsafe {
        let mut client = RECT::default();
        let (width, height) = if GetClientRect(hwnd, &mut client).is_ok() {
            ((client.right - client.left).max(1), (client.bottom - client.top).max(1))
        } else {
            (1, 1)
        };

        let mut origin = windows::Win32::Foundation::POINT { x: 0, y: 0 };
        if ClientToScreen(hwnd, &mut origin).as_bool() {
            log::debug!("客户区屏幕原点：({}, {})", origin.x, origin.y);
        }
        (width, height, (origin.x, origin.y))
    }
}

fn window_metrics(hwnd: HWND) -> ((i32, i32), (i32, i32)) {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            ((rect.left, rect.top), ((rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1)))
        } else {
            ((0, 0), (1, 1))
        }
    }
}

fn bitblt_client(hwnd: Option<HWND>) -> Result<CaptureFrame, CaptureError> {
    unsafe {
        let Some(hwnd) = hwnd else {
            return Err(CaptureError::NoWindow);
        };

        let (w, h, origin) = client_metrics(hwnd);

        let src_dc = GetDC(hwnd);
        if src_dc.0.is_null() {
            return Err(CaptureError::BitBlt("GetDC 失败".into()));
        }

        let dst_dc = CreateCompatibleDC(src_dc);
        let bmp = CreateCompatibleBitmap(src_dc, w, h);
        let old = SelectObject(dst_dc, HGDIOBJ::from(bmp));
        BitBlt(dst_dc, 0, 0, w, h, src_dc, 0, 0, SRCCOPY)
            .map_err(|error| CaptureError::BitBlt(format!("BitBlt 失败：{error}")))?;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let stride = (w as usize) * 4;
        let mut buffer = vec![0u8; stride * (h as usize)];
        let scanned = GetDIBits(dst_dc, bmp, 0, h as u32, Some(buffer.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
        if scanned == 0 {
            return Err(CaptureError::BitBlt("GetDIBits 失败".into()));
        }

        SelectObject(dst_dc, old);
        let _ = DeleteObject(HGDIOBJ::from(bmp));
        let _ = DeleteDC(dst_dc);
        let _ = ReleaseDC(hwnd, src_dc);

        Ok(CaptureFrame { bgra: buffer, width: w, height: h, client_origin: origin })
    }
}

// ---------- Tauri command ----------

#[derive(Serialize)]
pub struct CapturePayload {
    pub width: i32,
    pub height: i32,
    /// PNG 的 base64（前端 <img src="data:image/png;base64,..."> 直接显示）
    pub png_base64: String,
}

fn frame_to_png_b64(frame: &CaptureFrame) -> Result<String, String> {
    use image::ImageEncoder;
    let expected = (frame.width as usize) * (frame.height as usize) * 4;
    if frame.bgra.len() < expected {
        return Err(format!("画面数据不完整：{} 字节，应为 {expected}", frame.bgra.len()));
    }
    let mut rgba = vec![0u8; expected];
    for (source, target) in frame.bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        target[0] = source[2];
        target[1] = source[1];
        target[2] = source[0];
        target[3] = 255;
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png))
        .write_image(&rgba, frame.width as u32, frame.height as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG 编码失败：{e}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(png))
}

/// 按所选截图方式截取目标窗口客户区，返回 PNG base64 给前端预览
#[tauri::command]
pub fn capture_now(hwnd: Option<isize>, method: CaptureMethod) -> Result<CapturePayload, String> {
    let frame = capture_client_frame(hwnd, method).map_err(|e| e.to_string())?;
    let png_base64 = frame_to_png_b64(&frame)?;
    Ok(CapturePayload { width: frame.width, height: frame.height, png_base64 })
}
