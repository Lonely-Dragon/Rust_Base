import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  CaptureMethod,
  CapturePayload,
  ToastKind,
  WindowInfoDto,
} from "../types";

interface Props {
  activated: boolean;
  onToast: (kind: ToastKind, message: string) => void;
}

/// 截图方式候选（txgxgj 原始三选项）
const CAPTURE_METHODS: [CaptureMethod, string][] = [
  ["Wgc", "WGC — Windows Graphics Capture，失败自动降级"],
  ["BitBltRenderFull", "BitBlt_RenderFull — 目前与 BitBlt 同路"],
  ["BitBlt", "BitBlt — GetDC + BitBlt，兼容性最好"],
];

/// 交互方式候选（txgxgj 原始六项，label/hint 对应 panel_interact）
const INTERACTION_METHODS: { id: string; label: string; hint: string }[] = [
  {
    id: "PostMessage",
    label: "PostMessage — 后台消息",
    hint: "不移动鼠标、不抢焦点；带输入保护的应用可能完全不响应",
  },
  {
    id: "PyDirect",
    label: "PyDirect — 前台点击（推荐）",
    hint: "真实鼠标点击，兼容性最好；会移动鼠标并需要窗口可见",
  },
  {
    id: "Genshin",
    label: "Genshin — 后台 Unity",
    hint: "支持部分 Unity 应用的后台点击",
  },
  {
    id: "ForegroundPostMessage",
    label: "ForegroundPostMessage — 半后台",
    hint: "SetCursorPos 移动鼠标到屏幕坐标后发送消息",
  },
  {
    id: "Ok",
    label: "OK 框架 — 后台动态命中",
    hint: "按坐标动态挑选子窗口 PostMessage；需以管理员启动",
  },
  {
    id: "PyInput",
    label: "PyInput — 前台点击",
    hint: "子进程调用 pynput 做真实前台点击；需以管理员启动",
  },
];

const METHOD_KEY = "capture_method";
const INTERACTION_KEY = "interaction_method";

function truncate(s: string, maxChars: number): string {
  return s.length <= maxChars ? s : s.slice(0, Math.max(1, maxChars - 1)) + "…";
}

/// 主页（原「截图方式」页）：选择窗口 + 截图方式 + 交互方式 + 预览
export default function HomePage({ activated, onToast }: Props) {
  const [windows, setWindows] = useState<WindowInfoDto[]>([]);
  const [filter, setFilter] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [selectedHwnd, setSelectedHwnd] = useState<number | null>(null);
  const [capturing, setCapturing] = useState(false);
  const [preview, setPreview] = useState<(CapturePayload & { at: string }) | null>(null);
  const [method, setMethod] = useState<CaptureMethod>(
    () => (localStorage.getItem(METHOD_KEY) as CaptureMethod | null) ?? "Wgc",
  );
  const [interaction, setInteraction] = useState<string>(
    () => localStorage.getItem(INTERACTION_KEY) ?? "PyDirect",
  );

  function chooseMethod(m: CaptureMethod) {
    setMethod(m);
    localStorage.setItem(METHOD_KEY, m);
  }

  function chooseInteraction(id: string) {
    setInteraction(id);
    localStorage.setItem(INTERACTION_KEY, id);
  }

  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const list = await invoke<WindowInfoDto[]>("windows_refresh");
      setWindows(list);
      // 唯一命中自动选中（对齐 txgxgj auto_select_if_unique）
      setSelectedHwnd((cur) => {
        if (cur !== null) return cur;
        const q = filter.trim().toLowerCase();
        const matched = q
          ? list.filter((w) => w.title.toLowerCase().includes(q) || w.exe.toLowerCase().includes(q))
          : list;
        if (matched.length === 1 && matched[0].hwnd !== 0) {
          onToast("info", `已自动选择唯一命中的窗口：${truncate(matched[0].title, 22)}`);
          return matched[0].hwnd;
        }
        return null;
      });
    } catch (err) {
      onToast("error", `枚举窗口失败：${err}`);
    } finally {
      setRefreshing(false);
    }
  }, [filter, onToast]);

  // 首次进入自动枚举
  useEffect(() => {
    refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const q = filter.trim().toLowerCase();
  const matched = q
    ? windows.filter((w) => w.title.toLowerCase().includes(q) || w.exe.toLowerCase().includes(q))
    : windows;

  async function capture() {
    if (!activated) {
      onToast("warn", "激活码未通过校验，请先在顶部完成激活");
      return;
    }
    if (selectedHwnd === null) {
      onToast("warn", "请先在「选择窗口」中选择一个窗口");
      return;
    }
    setCapturing(true);
    try {
      const payload = await invoke<CapturePayload>("capture_now", {
        hwnd: selectedHwnd,
        method,
      });
      setPreview({
        ...payload,
        at: new Date().toLocaleTimeString("zh-CN", { hour12: false }),
      });
      onToast("info", `已抓取画面 ${payload.width} × ${payload.height}（仅内存，未保存）`);
    } catch (err) {
      onToast("error", `截图失败：${err}`);
    } finally {
      setCapturing(false);
    }
  }

  return (
    <div>
      <div className="page-title-row">
        <span className="page-title">主页</span>
      </div>

      <div className="capture-top-grid">
        {/* 选择窗口卡 */}
        <div className="card">
          <h3 className="card-title">选择窗口</h3>
          <div className="window-search-row">
            <input
              className="count-input grow"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder="搜索标题或进程名..."
            />
            <button type="button" className="btn" onClick={refresh} disabled={refreshing}>
              ⟳ 刷新
            </button>
          </div>
          <div className="hint" style={{ margin: "6px 0" }}>
            {refreshing ? (
              "正在枚举当前程序…"
            ) : windows.length === 0 ? (
              "（暂无窗口，点「刷新」枚举）"
            ) : q === "" ? (
              `共 ${windows.length} 个窗口`
            ) : (
              <span className={matched.length === 0 ? "" : "hint-accent"}>
                共 {windows.length} 个窗口，命中 {matched.length}
              </span>
            )}
          </div>
          <div className="window-list">
            {matched.map((w) => {
              const selected = selectedHwnd === w.hwnd && w.hwnd !== 0;
              const tag = w.hwnd === 0 ? "后台进程" : w.background ? "后台窗口" : "";
              return (
                <button
                  key={`${w.hwnd}-${w.title}`}
                  type="button"
                  className={`window-item${selected ? " selected" : ""}`}
                  onClick={() => {
                    if (w.hwnd === 0) {
                      onToast("warn", "该后台程序没有窗口，无法作为操作目标");
                    } else {
                      setSelectedHwnd(w.hwnd);
                    }
                  }}
                >
                  <span className={`window-dot ${w.hwnd === 0 ? "idle" : w.visible ? "ok" : "warn"}`} />
                  <span className="window-label">
                    {truncate(w.title, 22)} [{w.exe || "未知进程"}]
                    {w.w > 0 && w.h > 0 ? `  ${w.w}x${w.h}` : ""}
                    {tag ? `  · ${tag}` : ""}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* 截图方式卡：可选项列表 */}
        <div className="card">
          <h3 className="card-title">选择截图方式</h3>
          <div className="method-list">
            {CAPTURE_METHODS.map(([m, label]) => (
              <label
                key={m}
                className={`method-item${method === m ? " selected" : ""}`}
              >
                <input
                  type="radio"
                  name="capture-method"
                  checked={method === m}
                  onChange={() => chooseMethod(m)}
                />
                <span className="m-label">{label}</span>
              </label>
            ))}
          </div>
        </div>

        {/* 交互方式卡：txgxgj 原始六项 */}
        <div className="card">
          <h3 className="card-title">选择交互方式</h3>
          <div className="method-list">
            {INTERACTION_METHODS.map((m) => (
              <label
                key={m.id}
                className={`method-item${interaction === m.id ? " selected" : ""}`}
              >
                <input
                  type="radio"
                  name="interaction-method"
                  checked={interaction === m.id}
                  onChange={() => chooseInteraction(m.id)}
                />
                <span>
                  <span className="m-label">{m.label}</span>
                  <br />
                  <span className="m-hint">{m.hint}</span>
                </span>
              </label>
            ))}
          </div>
        </div>
      </div>

      {/* 预览卡 */}
      <div className="card" style={{ marginTop: 16 }}>
        <div className="preview-toolbar">
          <h3 className="card-title">截图预览</h3>
          <div style={{ flex: 1 }} />
          <span className="hint">画面只用于识别与预览，不会保存到磁盘</span>
          <button type="button" className="btn btn-primary" onClick={capture} disabled={capturing}>
            {capturing ? "截图中…" : "📷 截图"}
          </button>
        </div>
        <div className="preview-body">
          {preview ? (
            <img
              className="preview-img"
              src={`data:image/png;base64,${preview.png_base64}`}
              alt="capture preview"
            />
          ) : (
            <span className="hint">
              {selectedHwnd === null
                ? "请先在「选择窗口」中选择一个窗口"
                : "暂无画面，点击右上角「📷 截图」开始"}
            </span>
          )}
        </div>
        {preview && (
          <div className="hint" style={{ marginTop: 6 }}>
            {preview.at} · {preview.width} × {preview.height} · 未保存
          </div>
        )}
      </div>
    </div>
  );
}
