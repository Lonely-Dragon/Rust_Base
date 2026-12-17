// task.rs — Python 脚本任务执行器
//
// 【项目约定】任务逻辑一律写 Python 脚本（scripts/tasks/*.py），不用 Rust 写任务脚本。
// Rust 只做调度壳：
//   前端 invoke task_start(mode, count)
//     → 后台线程按轮次执行 `python scripts/tasks/<script>.py <round> <count>`
//     → stdout/stderr 逐行 emit task-log（日志页可见）
//     → 每轮成功 emit task-progress，整体结束 emit task-record
// 脚本退出码 0 = 成功；非 0 = 失败（任务立即以 failed 结束，后续轮次不再执行）。
// 脚本可用参数/环境变量：argv[1]=当前轮次(1-based)，argv[2]=总轮数；
// 环境变量 TASK_MODE / TASK_ROUND / TASK_TOTAL / TASK_SCRIPTS_DIR（脚本所在目录，也是 cwd）。

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Windows：子进程不弹黑框
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 任务运行时状态：running 防止重复启动，stop 用于请求停止
#[derive(Default)]
pub struct TaskRuntime {
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// 当前正在跑的 Python 子进程 PID（停止时 taskkill /T /F 立即终止）
    child_pid: Arc<Mutex<Option<u32>>>,
}

impl TaskRuntime {
    /// 供退出清理使用：请求停止（RunEvent::Exit 里调用）
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.kill_child();
    }

    fn kill_child(&self) {
        if let Ok(mut slot) = self.child_pid.lock() {
            if let Some(pid) = slot.take() {
                kill_pid(pid);
            }
        }
    }

    /// 模板预留：RunEvent::Exit 收尾时判断是否需要等待线程
    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

/// 任务模式 → Python 脚本文件名（全部在 scripts/tasks/ 下）
fn script_for_mode(mode: &str) -> Option<&'static str> {
    match mode {
        "任务A" => Some("task_a.py"),
        "任务B" => Some("task_b.py"),
        "一键执行" => Some("all.py"),
        _ => None,
    }
}

/// 依次尝试若干候选目录，找到第一个存在的脚本
fn resolve_script(name: &str) -> Result<PathBuf, String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("TASK_SCRIPTS_DIR") {
        if !dir.is_empty() {
            dirs.push(PathBuf::from(dir));
        }
    }
    // exe 所在目录及其上最多 6 级祖先（开发构建在 src-tauri/target/debug 下能找到项目根）
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(Path::to_path_buf);
        for _ in 0..6 {
            match cur {
                Some(d) => {
                    dirs.push(d.join("scripts").join("tasks"));
                    cur = d.parent().map(Path::to_path_buf);
                }
                None => break,
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("scripts").join("tasks"));
        dirs.push(cwd.join("..").join("scripts").join("tasks"));
    }

    for dir in &dirs {
        let p = dir.join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(format!(
        "未找到任务脚本 scripts/tasks/{name}（在 exe 所在目录及上级目录中查找）"
    ))
}

/// 可用的 Python 启动方式：优先环境变量 PYTHON，其次 python，最后 py -3
struct PythonCmd {
    program: String,
    pre_args: Vec<String>,
}

impl PythonCmd {
    fn command(&self) -> Command {
        let mut c = Command::new(&self.program);
        c.args(&self.pre_args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        c
    }
}

/// 便携包约定的自带 Python 位置（相对 exe 同目录），返回实际存在的可执行文件。
fn portable_python_paths(exe_dir: &Path) -> Vec<PathBuf> {
    ["python\\python.exe", "runtime\\python.exe"]
        .iter()
        .map(|rel| exe_dir.join(rel))
        .filter(|p| p.is_file())
        .collect()
}

fn resolve_python() -> Result<PythonCmd, String> {
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    if let Ok(p) = std::env::var("PYTHON") {
        if !p.is_empty() {
            candidates.push((p, Vec::new()));
        }
    }
    // 便携包：exe 同级自带的 Python 运行时（<exe目录>\python\python.exe）优先于系统 Python
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        for p in portable_python_paths(&dir) {
            candidates.push((p.to_string_lossy().into_owned(), Vec::new()));
        }
    }
    candidates.push(("python".into(), Vec::new()));
    candidates.push(("py".into(), vec!["-3".into()]));

    for (program, pre_args) in candidates {
        let ok = Command::new(&program)
            .args(&pre_args)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Ok(PythonCmd { program, pre_args });
        }
    }
    Err("未找到可用的 Python（需 exe 同级 python\\python.exe、PATH 中的 python / py -3，或设置环境变量 PYTHON）".into())
}

/// 终止 Python 子进程（连同它自己派生的子进程）
fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

#[derive(Serialize, Clone)]
pub struct TaskRecord {
    pub mode: String,
    /// success | interrupted | failed
    pub status: String,
    pub message: String,
}

/// 执行一轮 Python 脚本。
/// 返回 Ok(()) = 脚本退出码 0；Err(原因) = 启动失败或退出码非 0。
/// emit_log(行文本, 是否 stderr) 在 stdout/stderr 每行到达时调用。
fn run_round(
    python: &PythonCmd,
    script_path: &Path,
    mode: &str,
    round: u32,
    total: u32,
    child_pid: &Mutex<Option<u32>>,
    mut emit_log: impl FnMut(&str, bool),
) -> Result<(), String> {
    let script_dir = script_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let mut cmd = python.command();
    cmd.arg(script_path)
        .arg(round.to_string())
        .arg(total.to_string())
        .current_dir(&script_dir)
        .env("TASK_MODE", mode)
        .env("TASK_ROUND", round.to_string())
        .env("TASK_TOTAL", total.to_string())
        .env("TASK_SCRIPTS_DIR", &script_dir)
        // 强制子进程 stdout/stderr 用 UTF-8，Rust 侧按 UTF-8 逐行读取
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child: Child = cmd.spawn().map_err(|e| format!("启动 Python 失败：{e}"))?;
    if let Ok(mut slot) = child_pid.lock() {
        *slot = Some(child.id());
    }

    // stdout / stderr 各开一个读线程写入 channel，避免大量输出阻塞管道
    let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
    let out_tx = tx.clone();
    let out_handle = child.stdout.take().map(|out| {
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = out_tx.send((false, line));
            }
        })
    });
    let err_handle = child.stderr.take().map(|err| {
        thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx.send((true, line));
            }
        })
    });

    let status = child.wait();
    if let Some(h) = out_handle {
        let _ = h.join();
    }
    if let Some(h) = err_handle {
        let _ = h.join();
    }
    for (is_err, line) in rx.try_iter() {
        emit_log(&line, is_err);
    }
    if let Ok(mut slot) = child_pid.lock() {
        *slot = None;
    }

    let status = status.map_err(|e| format!("等待脚本失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("脚本失败（退出码 {:?}），详见日志", status.code()))
    }
}

/// 启动任务：后台线程按 count 轮执行对应的 Python 脚本。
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

    let script_name =
        script_for_mode(&mode).ok_or_else(|| format!("未知任务模式「{mode}」，没有配置对应的 Python 脚本"))?;
    let script_path = resolve_script(script_name)?;
    let python = resolve_python()?;

    runtime.running.store(true, Ordering::SeqCst);
    runtime.stop.store(false, Ordering::SeqCst);

    let stop = runtime.stop.clone();
    let running = runtime.running.clone();
    let child_pid = runtime.child_pid.clone();

    thread::spawn(move || {
        let _ = app.emit("task-started", &mode);

        let mut done = 0u32;
        let mut interrupted = false;
        let mut failure: Option<String> = None;

        for round in 1..=count {
            if stop.load(Ordering::SeqCst) {
                interrupted = true;
                break;
            }

            let result = run_round(
                &python,
                &script_path,
                &mode,
                round,
                count,
                &child_pid,
                |text, is_err| {
                    let level = if is_err { "warn" } else { "info" };
                    let _ = app.emit(
                        "task-log",
                        serde_json::json!({ "mode": &mode, "level": level, "text": text }),
                    );
                },
            );

            if stop.load(Ordering::SeqCst) {
                interrupted = true;
                break;
            }
            match result {
                Ok(()) => {
                    done = round;
                    let _ = app.emit(
                        "task-progress",
                        serde_json::json!({ "mode": mode, "current": round, "total": count }),
                    );
                }
                Err(msg) => {
                    failure = Some(format!("「{mode}」第 {round}/{count} 轮{msg}"));
                    break;
                }
            }
        }

        let record = if interrupted {
            TaskRecord {
                mode: mode.clone(),
                status: "interrupted".into(),
                message: format!("「{mode}」在执行 {done}/{count} 轮后被停止"),
            }
        } else if let Some(msg) = failure {
            TaskRecord {
                mode: mode.clone(),
                status: "failed".into(),
                message: msg,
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

/// 请求停止：立即终止正在跑的 Python 脚本，后续轮次不再执行
#[tauri::command]
pub fn task_stop(runtime: State<'_, TaskRuntime>) {
    runtime.request_stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_maps_to_python_script() {
        assert_eq!(script_for_mode("任务A"), Some("task_a.py"));
        assert_eq!(script_for_mode("任务B"), Some("task_b.py"));
        assert_eq!(script_for_mode("一键执行"), Some("all.py"));
        assert_eq!(script_for_mode("不存在的任务"), None);
    }

    #[test]
    fn script_lookup_finds_task_scripts() {
        let p = resolve_script("task_a.py").expect("应能找到 scripts/tasks/task_a.py");
        assert!(p.is_file());
        assert!(resolve_script("all.py").is_ok());
    }

    #[test]
    fn python_is_available() {
        resolve_python().expect("应能找到可用的 Python");
    }

    #[test]
    fn portable_python_is_detected_next_to_exe() {
        let dir = std::env::temp_dir().join("rust_base_task_test_portable");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("python")).unwrap();
        std::fs::write(dir.join("python").join("python.exe"), b"fake").unwrap();
        let found = portable_python_paths(&dir);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("python\\python.exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_round_executes_python_script() {
        let python = resolve_python().unwrap();
        let script = resolve_script("task_a.py").unwrap();
        let slot = Mutex::new(None);
        let mut lines: Vec<(bool, String)> = Vec::new();
        run_round(&python, &script, "任务A", 1, 2, &slot, |t, e| {
            lines.push((e, t.to_string()))
        })
        .expect("task_a.py 第 1/2 轮应成功");
        assert!(lines.iter().any(|(e, t)| !*e && t.contains("1/2")), "应收到 stdout 行");
        assert!(slot.lock().unwrap().is_none(), "结束后 PID 槽应清空");
    }

    #[test]
    fn run_round_reports_nonzero_exit_code() {
        let python = resolve_python().unwrap();
        let dir = std::env::temp_dir().join("rust_base_task_test");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fail_script.py");
        std::fs::write(&script, "import sys\nprint('boom')\nsys.exit(3)\n").unwrap();

        let slot = Mutex::new(None);
        let mut lines: Vec<(bool, String)> = Vec::new();
        let err = run_round(&python, &script, "任务A", 1, 1, &slot, |t, e| {
            lines.push((e, t.to_string()))
        })
        .expect_err("非 0 退出码应返回 Err");
        assert!(err.contains('3'), "错误信息应包含退出码: {err}");
        assert!(lines.iter().any(|(_, t)| t.contains("boom")));
    }
}
