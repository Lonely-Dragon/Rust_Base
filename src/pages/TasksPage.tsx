import { useState } from "react";
import ModeTabs from "../components/ModeTabs";
import { invoke } from "@tauri-apps/api/core";
import type { TaskConfig, TaskRecord, ToastKind } from "../types";

type Mode = "一键执行" | "任务A" | "任务B";

const MODES: [Mode, string][] = [
  ["一键执行", "一键执行"],
  ["任务A", "任务A"],
  ["任务B", "任务B"],
];

interface Props {
  config: TaskConfig;
  onConfigChange: (config: TaskConfig) => void;
  records: TaskRecord[];
  running: boolean;
  activated: boolean;
  onToast: (kind: ToastKind, message: string) => void;
}

export default function TasksPage({ config, onConfigChange, records, running, activated, onToast }: Props) {
  const [mode, setMode] = useState<Mode>("一键执行");

  function switchMode(m: Mode) {
    setMode(m);
    onConfigChange({ ...config, mode: m });
  }

  async function startOne(mode: string, count: number) {
    if (!activated) {
      onToast("warn", "激活码未通过校验，请先在顶部完成激活");
      return;
    }
    if (count === 0) {
      onToast("warn", "请先勾选至少一个任务");
      return;
    }
    try {
      await invoke("task_start", { mode, count });
    } catch (err) {
      onToast("error", String(err));
    }
  }

  async function stop() {
    try {
      await invoke("task_stop");
    } catch {
      /* 忽略重复停止 */
    }
  }

  return (
    <div>
      <div className="page-title-row">
        <span className="page-title">任务</span>
        <ModeTabs<Mode> value={mode} options={MODES} onChange={switchMode} />
      </div>

      {mode === "一键执行" && (
        <div className="card">
          <p className="hint">
            一键按顺序执行勾选的任务，每个任务各记一条执行记录；次数与各任务页签共用同一配置。
            任务逻辑是 Python 脚本（scripts/tasks/all.py，内部依次调用 task_a.py / task_b.py）。
          </p>
          <div style={{ marginTop: 12 }}>
            <span className="field-label">执行内容</span>
            <div style={{ marginTop: 6 }}>
              {(["taskA", "taskB"] as const).map((key) => (
                <div className="exec-row" key={key}>
                  <label className="exec-check">
                    <input
                      type="checkbox"
                      checked={config.checks[key]}
                      onChange={(e) =>
                        onConfigChange({
                          ...config,
                          checks: { ...config.checks, [key]: e.target.checked },
                        })
                      }
                    />
                    {key === "taskA" ? "任务A" : "任务B"}
                  </label>
                  <input
                    type="number"
                    className="count-input"
                    min={1}
                    max={99}
                    value={config.counts[key]}
                    onChange={(e) =>
                      onConfigChange({
                        ...config,
                        counts: { ...config.counts, [key]: clampCount(e.target.value) },
                      })
                    }
                  />
                  <span className="hint">次</span>
                </div>
              ))}
            </div>
          </div>
          <div style={{ marginTop: 16 }}>
            {running ? (
              <button type="button" className="btn" onClick={stop}>
                停止运行
              </button>
            ) : (
              <button type="button" className="btn btn-primary" onClick={() => startOne("一键执行", currentTotal(config))}>
                开始运行
              </button>
            )}
          </div>
        </div>
      )}

      {mode !== "一键执行" && (
        <div className="card">
          <p className="hint">
            执行「{mode}」请点击下方「开始运行」；右上角「开始运行」按钮同样生效。
            任务逻辑是 Python 脚本：<code>scripts/tasks/{mode === "任务A" ? "task_a.py" : "task_b.py"}</code>；
            停止会立即终止正在运行的脚本。
          </p>
          <div className="exec-row" style={{ marginTop: 12 }}>
            <span className="field-label exec-label">执行次数</span>
            <input
              type="number"
              className="count-input"
              min={1}
              max={99}
              value={config.counts[mode === "任务A" ? "taskA" : "taskB"]}
              onChange={(e) =>
                onConfigChange({
                  ...config,
                  counts: {
                    ...config.counts,
                    [mode === "任务A" ? "taskA" : "taskB"]: clampCount(e.target.value),
                  },
                })
              }
            />
            <span className="hint">轮</span>
          </div>
          <div style={{ marginTop: 16 }}>
            {running ? (
              <button type="button" className="btn" onClick={stop}>
                停止运行
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => startOne(mode, config.counts[mode === "任务A" ? "taskA" : "taskB"])}
              >
                开始运行
              </button>
            )}
          </div>
        </div>
      )}

      <div className="card" style={{ marginTop: 16 }}>
        <span className="field-label">执行记录</span>
        <div className="record-list" style={{ marginTop: 10 }}>
          {records.length === 0 ? (
            <div className="empty-tip">暂无执行记录，点「开始运行」执行 Python 任务脚本（scripts/tasks/*.py，每轮约 0.6 秒）</div>
          ) : (
            records.map((r) => (
              <div className="record-item" key={r.id}>
                <span className={`record-dot ${r.status}`} />
                <span className="record-mode">{r.mode}</span>
                <span className="record-msg">{r.message}</span>
                <span className="record-time">{r.at}</span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

function clampCount(v: string): number {
  const n = Math.floor(Number(v));
  if (Number.isNaN(n)) return 1;
  return Math.min(99, Math.max(1, n));
}

function currentTotal(config: TaskConfig): number {
  return (
    (config.checks.taskA ? config.counts.taskA : 0) +
    (config.checks.taskB ? config.counts.taskB : 0)
  );
}
