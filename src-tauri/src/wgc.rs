// wgc.rs — Windows Graphics Capture（WGC）窗口抓帧（移植自 txgxgj）。
//
// 流程：
//   1. RoInitialize(MTA) — WinRT 调用需要当前线程处于某个套间里；
//   2. 建 D3D11 设备（BGRA 支持）并包装成 WinRT IDirect3DDevice；
//   3. 用 IGraphicsCaptureItemInterop 从 HWND 建 GraphicsCaptureItem；
//   4. 建 FreeThreaded 帧池 + 捕获会话并 StartCapture；
//   5. TryGetNextFrame 取帧 → CopyResource 到 CPU 可读的 staging 纹理 → 逐行拷出 BGRA。
//
// 会话按「窗口 + 客户区尺寸」缓存复用：反复抓帧时重建会话代价太高。
// 帧只留在内存里，不写文件。

use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use windows::core::{factory, Interface};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

/// 单次抓帧最多等待多久（窗口停止渲染时 TryGetNextFrame 会一直没有帧）。
const FRAME_TIMEOUT: Duration = Duration::from_millis(1200);
/// 帧池轮询间隔。
const POLL_INTERVAL: Duration = Duration::from_millis(8);
/// 帧池缓冲数量。
const FRAME_BUFFERS: i32 = 2;

/// 抓到的画面：BGRA 紧凑排列。
pub struct Grab {
    pub bgra: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

/// 会话缓存（同一时刻只服务一个窗口）。
static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();

fn session_slot() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

/// 当前系统是否支持 WGC（Win10 1803+）。
pub fn is_supported() -> bool {
    init_apartment();
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

/// WinRT 调用要求当前线程处于某个套间里；重复初始化会返回状态码，忽略即可。
fn init_apartment() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

/// 抓一帧目标窗口的客户区。
pub fn grab_client(hwnd: isize, width: i32, height: i32) -> Result<Grab> {
    init_apartment();

    let mut slot = session_slot().lock();
    let reusable = match slot.as_ref() {
        Some(session) => session.hwnd == hwnd && session.width == width && session.height == height,
        None => false,
    };
    if !reusable {
        *slot = None;
        *slot = Some(Session::open(hwnd, width, height)?);
    }

    let result = slot.as_mut().expect("WGC 会话已就绪").grab();
    if result.is_err() {
        // 会话可能已经失效（窗口关闭 / 停止渲染），丢掉它，下次重建。
        *slot = None;
    }
    result
}

struct Session {
    hwnd: isize,
    width: i32,
    height: i32,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// CPU 可读的回读纹理（尺寸变化时重建）。
    staging: Option<ID3D11Texture2D>,
    staging_size: (u32, u32),
}

impl Session {
    fn open(hwnd: isize, width: i32, height: i32) -> Result<Self> {
        unsafe {
            let (device, context) = create_device()?;

            let winrt_device: IDirect3DDevice = {
                let dxgi: IDXGIDevice = device.cast().context("取 IDXGIDevice 失败")?;
                CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
                    .context("包装 WinRT Direct3D 设备失败")?
                    .cast()
                    .context("转换为 IDirect3DDevice 失败")?
            };

            let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .context("取 WGC 捕获项工厂失败")?;
            let item: GraphicsCaptureItem = interop
                .CreateForWindow(HWND(hwnd as *mut c_void))
                .context("创建捕获项失败（该窗口可能不允许采集）")?;
            let size = item.Size().context("读取捕获尺寸失败")?;

            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt_device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                FRAME_BUFFERS,
                size,
            )
            .context("创建帧池失败")?;
            let session = pool.CreateCaptureSession(&item).context("创建捕获会话失败")?;
            // 鼠标指针不进画面；黄色采集边框只有 Win11 能关，关不掉就忽略。
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            session.StartCapture().context("启动捕获失败")?;

            log::info!(
                "WGC 会话已启动：窗口 {hwnd:#x}，客户区 {width}×{height}，捕获尺寸 {}×{}",
                size.Width,
                size.Height
            );

            Ok(Self { hwnd, width, height, device, context, pool, session, staging: None, staging_size: (0, 0) })
        }
    }

    fn grab(&mut self) -> Result<Grab> {
        let deadline = Instant::now() + FRAME_TIMEOUT;
        loop {
            match self.pool.TryGetNextFrame() {
                Ok(frame) => {
                    let result = unsafe { self.read(&frame) };
                    let _ = frame.Close();
                    return result;
                }
                Err(_) => {
                    if Instant::now() >= deadline {
                        return Err(anyhow!("等待 WGC 帧超时（窗口可能已最小化或停止渲染）"));
                    }
                    std::thread::sleep(POLL_INTERVAL);
                }
            }
        }
    }

    /// 把帧表面拷进 staging 纹理并从 CPU 读出来。
    unsafe fn read(&mut self, frame: &Direct3D11CaptureFrame) -> Result<Grab> {
        let surface = frame.Surface().context("读取帧表面失败")?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().context("取 DXGI 访问接口失败")?;
        let texture: ID3D11Texture2D = access.GetInterface().context("从帧表面取纹理失败")?;

        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);
        let size = (desc.Width, desc.Height);
        if self.staging.is_none() || self.staging_size != size {
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: desc.Width,
                Height: desc.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .context("创建回读纹理失败")?;
            self.staging = staging;
            self.staging_size = size;
        }

        let staging = self.staging.as_ref().expect("回读纹理已创建");
        self.context.CopyResource(staging, &texture);

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        self.context
            .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .context("映射回读纹理失败")?;

        let row = desc.Width as usize * 4;
        let mut bgra = vec![0u8; row * desc.Height as usize];
        for y in 0..desc.Height as usize {
            let source = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
            std::ptr::copy_nonoverlapping(source, bgra.as_mut_ptr().add(y * row), row);
        }
        self.context.Unmap(staging, 0);

        // WGC 帧的 alpha 可能是 0，预览只看颜色，统一按不透明处理。
        for pixel in bgra.chunks_exact_mut(4) {
            pixel[3] = 255;
        }

        Ok(Grab { bgra, width: desc.Width as i32, height: desc.Height as i32 })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

unsafe fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    D3D11CreateDevice(
        None::<&IDXGIAdapter>,
        D3D_DRIVER_TYPE_HARDWARE,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut context),
    )
    .context("创建 D3D11 设备失败")?;

    let device = device.ok_or_else(|| anyhow!("D3D11 设备为空"))?;
    let context = context.ok_or_else(|| anyhow!("D3D11 设备上下文为空"))?;
    Ok((device, context))
}
