// task.rs — 通用任务执行骨架：演示「UI 指令 → 后台线程 → 事件回报」的完整链路。
//
// 使用方式：把 thread::sleep 的模拟段替换成真实任务步骤（OCR / 点击 / 网络请求等），
// 事件名与负载结构保持不变即可复用前端的任务页 / 日志页。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// 任务运行时状态：running 防止重复启动，stop 用于请求优雅停止
#[derive(Default)]
pub struct TaskRuntime {
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl TaskRuntime {
    /// 供退出清理使用：请求停止并等待线程收尾（RunEvent::Exit 里调用）
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// 模板预留：RunEvent::Exit 收尾时判断是否需要等待线程
    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

#[derive(Serialize, Clone)]
pub struct TaskRecord {
    pub mode: String,
    /// success | interrupted | failed
    pub status: String,
    pub message: String,
}

/// 启动一个模拟任务：后台线程跑 count 轮，每轮 emit task-progress，
/// 结束（完成/中断）时 emit task-record。
#[tauri::command]
pub fn task_start(
    runtime: State<'_, TaskRuntime>,
    app: AppHandle,
    mode: String,
    count: u32,
) -> Result<(), String> {
    if runtime.running.load(Ordering::SeqCst) {
        return Err("已有任务在运行中".into());
    }
    if count == 0 {
        return Err("执行次数必须大于 0".into());
    }

    runtime.running.store(true, Ordering::SeqCst);
    runtime.stop.store(false, Ordering::SeqCst);

    let stop = runtime.stop.clone();
    let running = runtime.running.clone();

    thread::spawn(move || {
        let _ = app.emit("task-started", &mode);

        let mut done = 0u32;
        let mut interrupted = false;
        for i in 1..=count {
            if stop.load(Ordering::SeqCst) {
                interrupted = true;
                break;
            }
            // TODO: 替换为真实任务步骤；sleep 仅模拟耗时
            thread::sleep(Duration::from_millis(900));
            done = i;
            let _ = app.emit(
                "task-progress",
                serde_json::json!({ "mode": mode, "current": i, "total": count }),
            );
        }

        let record = if interrupted {
            TaskRecord {
                mode: mode.clone(),
                status: "interrupted".into(),
                message: format!("「{mode}」在执行 {done}/{count} 轮后被停止"),
            }
        } else {
            TaskRecord {
                mode: mode.clone(),
                status: "success".into(),
                message: format!("「{mode}」完成全部 {count} 轮"),
            }
        };
        let _ = app.emit("task-record", &record);
        running.store(false, Ordering::SeqCst);
    });

    Ok(())
}

/// 请求停止：当前一轮跑完后不再开下一轮（与 txgxgj 停止语义一致）
#[tauri::command]
pub fn task_stop(runtime: State<'_, TaskRuntime>) {
    runtime.request_stop();
}
