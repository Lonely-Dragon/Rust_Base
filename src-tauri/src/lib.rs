mod activation;
mod capture;
mod icon_library;
mod task;
mod windows_enum;
mod wgc;

use tauri::{Emitter, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(task::TaskRuntime::default())
        .invoke_handler(tauri::generate_handler![
            task::task_start,
            task::task_stop,
            activation::activation_bind,
            activation::activation_unbind,
            activation::activation_query,
            windows_enum::windows_refresh,
            capture::capture_now,
            icon_library::icons_list,
            icon_library::icons_import,
            icon_library::icons_dedupe,
            icon_library::icon_thumb,
            icon_library::icon_full,
            icon_library::icons_reveal,
        ])
        .setup(|app| {
            // 向前端广播就绪事件（前端 App.tsx 监听后写入日志页）
            app.emit("backend-ready", "Rust 后端已就绪")?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // 关闭窗口 = 事件循环结束 = 进程退出，后台线程由 OS 一并回收，无残留。
    // 若启动的工作线程持有句柄/需要保存状态，在 RunEvent::Exit 里优雅收尾：
    app.run(|_app, event| {
        if let RunEvent::Exit = event {
            // 例: task_runtime.request_stop() 后 join 线程句柄
        }
    });
}
