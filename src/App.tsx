import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import Sidebar from "./components/Sidebar";
import Header, { currentCount, formatRemaining } from "./components/Header";
import ToastStack from "./components/Toast";
import HomePage from "./pages/HomePage";
import TasksPage from "./pages/TasksPage";
import IconsPage from "./pages/IconsPage";
import LogsPage from "./pages/LogsPage";
import SettingsPage from "./pages/SettingsPage";
import type {
  ActivationInfo,
  ActivationState,
  LogEntry,
  PageId,
  TaskConfig,
  TaskRecord,
  ToastItem,
  ToastKind,
} from "./types";

let seq = 0;
const nextId = () => ++seq;
const now = () => new Date().toLocaleTimeString("zh-CN", { hour12: false });

const DEFAULT_CONFIG: TaskConfig = {
  mode: "一键执行",
  counts: { taskA: 2, taskB: 1 },
  checks: { taskA: false, taskB: false },
};

const ACTIVATION_KEY = "activation_code";

const INITIAL_ACTIVATION: ActivationState = {
  code: "",
  savedCode: "",
  remaining: null,
  busy: false,
  autoActivating: false,
  lastError: null,
  verified: false,
};

export default function App() {
  const [page, setPage] = useState<PageId>("home");
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [records, setRecords] = useState<TaskRecord[]>([]);
  const [running, setRunning] = useState(false);
  const [config, setConfig] = useState<TaskConfig>(DEFAULT_CONFIG);
  const [activation, setActivation] = useState<ActivationState>(INITIAL_ACTIVATION);

  const pushToast = useCallback((kind: ToastKind, message: string) => {
    const id = nextId();
    setToasts((t) => [...t.slice(-4), { id, kind, message }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 3600);
  }, []);

  const pushLog = useCallback((level: LogEntry["level"], text: string) => {
    setLogs((l) => [...l.slice(-499), { id: nextId(), level, text, at: now() }]);
  }, []);

  // 全局事件订阅：任务生命周期 → 记录 / 日志 / 状态
  useEffect(() => {
    const subs = [
      listen<string>("backend-ready", (e) => {
        pushLog("info", e.payload);
      }),
      listen<string>("task-started", (e) => {
        setRunning(true);
        pushLog("info", `任务「${e.payload}」已启动`);
      }),
      listen<{ mode: string; current: number; total: number }>("task-progress", (e) => {
        pushLog("info", `「${e.payload.mode}」进度 ${e.payload.current}/${e.payload.total}`);
      }),
      // Python 任务脚本的 stdout/stderr 逐行输出
      listen<{ mode: string; level: string; text: string }>("task-log", (e) => {
        const level = e.payload.level === "error" ? "error" : e.payload.level === "warn" ? "warn" : "info";
        pushLog(level, `[${e.payload.mode}] ${e.payload.text}`);
      }),
      listen<{ mode: string; status: string; message: string }>("task-record", (e) => {
        setRecords((r) =>
          [
            {
              id: nextId(),
              mode: e.payload.mode,
              status: e.payload.status as TaskRecord["status"],
              message: e.payload.message,
              at: now(),
            },
            ...r,
          ].slice(0, 100),
        );
        pushLog(e.payload.status === "success" ? "info" : "warn", e.payload.message);
        pushToast(e.payload.status === "interrupted" ? "warn" : "info", e.payload.message);
        setRunning(false);
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((un) => un()));
    };
  }, [pushLog, pushToast]);

  // ── 激活码体系（移植自 txgxgj）───────────────────────────
  const bindCode = useCallback(
    async (code: string, prevCode: string, auto: boolean) => {
      setActivation((a) => ({ ...a, busy: true, autoActivating: auto, lastError: null }));
      try {
        const info = await invoke<ActivationInfo>("activation_bind", {
          code,
          prevCode,
        });
        setActivation((a) => ({
          ...a,
          busy: false,
          autoActivating: false,
          lastError: null,
          savedCode: code,
          remaining: info.remaining,
          verified: info.remaining > 0,
          code,
        }));
        localStorage.setItem(ACTIVATION_KEY, code);
        if (info.remaining > 0) {
          pushToast("info", `激活成功，剩余 ${formatRemaining(info.remaining)}`);
        } else {
          pushToast("warn", "激活码已无剩余时间，操作已锁定");
        }
      } catch (err) {
        setActivation((a) => ({
          ...a,
          busy: false,
          autoActivating: false,
          verified: false,
          lastError: String(err),
        }));
        pushToast(
          auto ? "warn" : "error",
          auto ? `自动激活失败：${err}；请在顶部手动激活` : `激活失败：${err}`,
        );
      }
    },
    [pushToast],
  );

  // 启动自动激活：有保存过的激活码就自动做一次绑定校验
  useEffect(() => {
    const saved = localStorage.getItem(ACTIVATION_KEY) ?? "";
    if (!saved) return;
    setActivation((a) => ({ ...a, code: saved }));
    bindCode(saved, saved, true);
  }, [bindCode]);

  const handleActivate = useCallback(() => {
    const code = activation.code.trim();
    if (!code) {
      pushToast("warn", "请先输入激活码");
      return;
    }
    if (code === activation.savedCode) {
      // 与已保存一致 → 解除激活（对齐 txgxgj 按钮语义）
      setActivation((a) => ({ ...a, busy: true }));
      invoke("activation_unbind", { code: activation.savedCode })
        .then(() => {
          setActivation((a) => ({
            ...a,
            busy: false,
            verified: false,
            remaining: null,
            savedCode: "",
            code: "",
          }));
          localStorage.removeItem(ACTIVATION_KEY);
          pushToast("info", "已解除激活，所有操作已锁定");
        })
        .catch((err) => {
          setActivation((a) => ({ ...a, busy: false }));
          pushToast("error", `解除激活失败：${err}`);
        });
      return;
    }
    bindCode(code, activation.savedCode, false);
  }, [activation.code, activation.savedCode, bindCode, pushToast]);

  const handleQuery = useCallback(() => {
    const code = activation.savedCode;
    if (!code) return;
    setActivation((a) => ({ ...a, busy: true }));
    invoke<ActivationInfo>("activation_query", { code })
      .then((info) => {
        setActivation((a) => ({
          ...a,
          busy: false,
          remaining: info.remaining,
          verified: info.remaining > 0,
        }));
        pushToast("info", `剩余 ${formatRemaining(info.remaining)}`);
      })
      .catch((err) => {
        setActivation((a) => ({ ...a, busy: false, verified: false }));
        pushToast("error", `查询失败：${err}`);
      });
  }, [activation.savedCode, pushToast]);

  const activated = activation.verified && (activation.remaining ?? 0) > 0;

  // 顶栏 / F9：开始或停止当前页签对应的任务（未激活时拦截）
  const toggleStart = useCallback(() => {
    if (running) {
      invoke("task_stop").catch(() => {});
      return;
    }
    if (!activated) {
      pushToast("warn", "激活码未通过校验，请先在顶部完成激活");
      return;
    }
    const count = currentCount(config);
    if (count === 0) {
      pushToast("warn", "请先勾选至少一个任务");
      return;
    }
    invoke("task_start", { mode: config.mode, count }).catch((err) =>
      pushToast("error", String(err)),
    );
  }, [running, activated, config, pushToast]);

  // F9 全局热键
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F9") {
        e.preventDefault();
        toggleStart();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggleStart]);

  return (
    <div className="app">
      <Sidebar page={page} onSelect={setPage} />
      <div className="main">
        <Header
          running={running}
          config={config}
          activation={activation}
          onCodeChange={(code) => setActivation((a) => ({ ...a, code }))}
          onActivate={handleActivate}
          onQuery={handleQuery}
          onToggle={toggleStart}
        />
        <div className="content">
          {page === "home" && <HomePage activated={activated} onToast={pushToast} />}
          {page === "tasks" && (
            <TasksPage
              config={config}
              onConfigChange={setConfig}
              records={records}
              running={running}
              activated={activated}
              onToast={pushToast}
            />
          )}
          {page === "icons" && <IconsPage onToast={pushToast} />}
          {page === "logs" && <LogsPage logs={logs} onClear={() => setLogs([])} />}
          {page === "settings" && <SettingsPage />}
        </div>
      </div>
      <ToastStack toasts={toasts} />
    </div>
  );
}
