import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  DedupeReportDto,
  DeleteReportDto,
  IconEntryDto,
  ImagePayload,
  ImportReportDto,
  IconsPayload,
  ToastKind,
} from "../types";

interface Props {
  onToast: (kind: ToastKind, message: string) => void;
}

function humanSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.floor(bytes / 1024)} KB`;
  return `${bytes} B`;
}

function truncate(s: string, maxChars: number): string {
  return s.length <= maxChars ? s : s.slice(0, Math.max(1, maxChars - 1)) + "…";
}

function fileNameOf(rel: string): string {
  return rel.split(/[\\/]/).pop() ?? rel;
}

/// 可见时才加载缩略图（对齐 txgxgj 的分帧解码预算思路）
function IconTile({
  entry,
  selected,
  onClick,
  onDoubleClick,
  onContextMenu,
}: {
  entry: IconEntryDto;
  selected: boolean;
  onClick: (e: React.MouseEvent) => void;
  onDoubleClick: () => void;
  onContextMenu: (e: React.MouseEvent) => void;
}) {
  const [src, setSrc] = useState<string | null>(null);
  const ref = useRef<HTMLButtonElement>(null);
  const inView = useInView(ref);

  useEffect(() => {
    if (!inView || src) return;
    let alive = true;
    invoke<ImagePayload>("icon_thumb", { path: entry.path })
      .then((p) => alive && setSrc(p.data_url))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [inView, src, entry.path]);

  return (
    <button
      ref={ref}
      type="button"
      title={entry.rel}
      className={`icon-tile${selected ? " selected" : ""}`}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      onContextMenu={onContextMenu}
    >
      <span className="icon-thumb">
        {src ? <img src={src} alt={entry.rel} /> : <span className="hint">…</span>}
      </span>
      <span className="icon-name">{truncate(fileNameOf(entry.rel), 13)}</span>
      {selected && <span className="icon-check">✓</span>}
    </button>
  );
}

function useInView(ref: React.RefObject<HTMLElement | null>): boolean {
  const [inView, setInView] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el || inView) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setInView(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref, inView]);
  return inView;
}

/// 右键菜单状态：anchor 为 null 表示在空白处右键（背景菜单）。
interface MenuState {
  x: number;
  y: number;
  /** 菜单作用的图标 path 列表（右键某个图标时 = 当前选中的全部，或该图标本身）。 */
  paths: string[];
  anchor: string | null;
}

/// 图标库页（移植自 txgxgj，去掉 Unity 资源包解包）：
/// 扫描来源目录图片 → 复制入库（内容去重）→ 网格预览 → 大图浮层
/// 支持：单击多选 / Shift 连选 / Ctrl+A 全选 / 右键菜单（查看、定位、删除）/ Delete 键批量删除
export default function IconsPage({ onToast }: Props) {
  const [dir, setDir] = useState("");
  const [icons, setIcons] = useState<IconEntryDto[]>([]);
  const [filter, setFilter] = useState("");
  const [sourceDir, setSourceDir] = useState("");
  const [importing, setImporting] = useState(false);
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(() => new Set());
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [confirmPaths, setConfirmPaths] = useState<string[] | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [previewFull, setPreviewFull] = useState<(ImagePayload & { entry: IconEntryDto }) | null>(
    null,
  );
  const anchorRef = useRef<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const payload = await invoke<IconsPayload>("icons_list");
      setDir(payload.dir);
      setIcons(payload.entries);
      // 列表变了（删了/刷新了）之后，把已经不存在的选中项剔掉
      setSelectedPaths((prev) => {
        if (prev.size === 0) return prev;
        const alive = new Set(payload.entries.map((e) => e.path));
        const next = new Set([...prev].filter((p) => alive.has(p)));
        return next.size === prev.size ? prev : next;
      });
    } catch (err) {
      onToast("error", `读取图标库失败：${err}`);
    }
  }, [onToast]);

  useEffect(() => {
    reload();
  }, [reload]);

  const query = filter.trim().toLowerCase();
  const filtered = useMemo(
    () => (query ? icons.filter((i) => i.rel.toLowerCase().includes(query)) : icons),
    [icons, query],
  );

  const byPath = useMemo(() => {
    const map = new Map<string, IconEntryDto>();
    for (const entry of icons) map.set(entry.path, entry);
    return map;
  }, [icons]);

  const selectedEntries = useMemo(
    () => icons.filter((i) => selectedPaths.has(i.path)),
    [icons, selectedPaths],
  );

  // 右键菜单 / 确认框：点别处、按 Esc、窗口失焦或滚动时关掉
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener("mousedown", close);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
    };
  }, [menu]);

  // 键盘：Esc 关闭 / Delete 删除所选 / Ctrl+A 全选（输入框内不拦截）
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMenu(null);
        if (!deleting) setConfirmPaths(null);
        return;
      }
      const el = document.activeElement as HTMLElement | null;
      const tag = el?.tagName ?? "";
      if (tag === "INPUT" || tag === "TEXTAREA" || el?.isContentEditable) return;
      if (e.key === "Delete" && selectedPaths.size > 0 && !confirmPaths) {
        e.preventDefault();
        setMenu(null);
        setConfirmPaths([...selectedPaths]);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a" && filtered.length > 0) {
        e.preventDefault();
        setSelectedPaths(new Set(filtered.map((i) => i.path)));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedPaths, filtered, confirmPaths, deleting]);

  function tileClick(entry: IconEntryDto, e: React.MouseEvent) {
    setMenu(null);
    if (e.shiftKey && anchorRef.current) {
      const ids = filtered.map((i) => i.path);
      const a = ids.indexOf(anchorRef.current);
      const b = ids.indexOf(entry.path);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        setSelectedPaths((prev) => {
          const next = new Set(prev);
          for (let i = lo; i <= hi; i++) next.add(ids[i]);
          return next;
        });
        return;
      }
    }
    anchorRef.current = entry.path;
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(entry.path)) next.delete(entry.path);
      else next.add(entry.path);
      return next;
    });
  }

  function tileContextMenu(entry: IconEntryDto, e: React.MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (!selectedPaths.has(entry.path)) {
      // 右键的是未选中项：先把选择切到它（和资源管理器一致）
      anchorRef.current = entry.path;
      setSelectedPaths(new Set([entry.path]));
      setMenu({ x: e.clientX, y: e.clientY, paths: [entry.path], anchor: entry.path });
    } else {
      setMenu({
        x: e.clientX,
        y: e.clientY,
        paths: selectedEntries.map((i) => i.path),
        anchor: entry.path,
      });
    }
  }

  function blankContextMenu(e: React.MouseEvent) {
    if ((e.target as HTMLElement).closest(".icon-tile")) return;
    e.preventDefault();
    setMenu({ x: e.clientX, y: e.clientY, paths: [], anchor: null });
  }

  function selectAll() {
    setSelectedPaths(new Set(filtered.map((i) => i.path)));
  }

  function clearSelection() {
    setSelectedPaths(new Set());
    anchorRef.current = null;
  }

  async function importIcons() {
    const source = sourceDir.trim();
    if (!source) {
      onToast("warn", "请先填写来源目录");
      return;
    }
    setImporting(true);
    try {
      const report = await invoke<ImportReportDto>("icons_import", { source });
      onToast(
        "info",
        `导入完成：新增 ${report.added}，已存在 ${report.skipped}，重复跳过 ${report.deduped}，失败 ${report.failed}`,
      );
      await reload();
    } catch (err) {
      onToast("error", `导入图标失败：${err}`);
    } finally {
      setImporting(false);
    }
  }

  async function dedupe() {
    try {
      const report = await invoke<DedupeReportDto>("icons_dedupe");
      await reload();
      onToast(
        "info",
        report.removed === 0
          ? "去重完成：无重复"
          : `去重完成：删除重复 ${report.removed} 个（${humanSize(report.bytes)}）`,
      );
    } catch (err) {
      onToast("error", `去重失败：${err}`);
    }
  }

  async function openPreview(entry: IconEntryDto) {
    try {
      const full = await invoke<ImagePayload>("icon_full", { path: entry.path });
      setPreviewFull({ ...full, entry });
    } catch (err) {
      onToast("error", `加载大图失败：${err}`);
    }
  }

  async function reveal(path: string | null) {
    try {
      await invoke("icons_reveal", { path });
    } catch (err) {
      onToast("error", `打开目录失败：${err}`);
    }
  }

  async function doDelete(paths: string[]) {
    const pathSet = new Set(paths);
    const rels = icons.filter((i) => pathSet.has(i.path)).map((i) => i.rel);
    if (rels.length === 0) {
      setConfirmPaths(null);
      return;
    }
    setDeleting(true);
    try {
      const report = await invoke<DeleteReportDto>("icons_delete", { rels });
      if (report.failed > 0) {
        onToast(
          "error",
          `删除完成：成功 ${report.removed} 个，失败 ${report.failed} 个${
            report.errors[0] ? `（${report.errors[0]}）` : ""
          }`,
        );
      } else {
        onToast("info", `已删除 ${report.removed} 个图标（${humanSize(report.bytes)}）`);
      }
      // 大图浮层正显示被删的文件时一并关掉
      setPreviewFull((prev) => (prev && pathSet.has(prev.entry.path) ? null : prev));
      setConfirmPaths(null);
      await reload();
    } catch (err) {
      onToast("error", `删除失败：${err}`);
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div className="icons-page">
      <div className="page-title-row">
        <span className="page-title">图标库</span>
      </div>
      <p className="hint" style={{ marginBottom: 12 }}>
        「扫描并导入」收集来源目录里的图片资源（png / jpg / ico / bmp / gif / webp）并自动去重；单击多选（Shift
        连选、Ctrl+A 全选），双击看大图，右键菜单可删除，Delete 键删除所选。
      </p>

      <div className="icons-toolbar">
        <span className="field-label">来源目录</span>
        <input
          className="count-input grow"
          value={sourceDir}
          onChange={(e) => setSourceDir(e.target.value)}
          placeholder="例如 D:\Pictures"
        />
        <button
          type="button"
          className="btn btn-primary"
          onClick={importIcons}
          disabled={importing}
        >
          {importing ? "扫描中…" : "⇩ 扫描并导入"}
        </button>
        <input
          className="count-input"
          style={{ width: 180 }}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="搜索图标…"
        />
        <div style={{ flex: 1 }} />
        <button type="button" className="btn" onClick={reload}>
          ⟳ 刷新
        </button>
        <button type="button" className="btn" onClick={dedupe}>
          🧹 去重
        </button>
        <button type="button" className="btn" onClick={() => reveal(null)}>
          打开目录
        </button>
      </div>

      <div className="icons-selbar">
        <button
          type="button"
          className="btn btn-sm"
          onClick={selectAll}
          disabled={filtered.length === 0}
        >
          全选
        </button>
        <button
          type="button"
          className="btn btn-sm"
          onClick={clearSelection}
          disabled={selectedPaths.size === 0}
        >
          清空选择
        </button>
        <button
          type="button"
          className="btn btn-sm btn-danger"
          onClick={() => setConfirmPaths([...selectedPaths])}
          disabled={selectedPaths.size === 0}
        >
          🗑 删除所选{selectedPaths.size > 0 ? `（${selectedPaths.size}）` : ""}
        </button>
        <span className="hint">
          {selectedPaths.size > 0 ? `已选 ${selectedPaths.size} 个` : "未选择 · 单击图标多选"}
        </span>
      </div>

      <div className="hint" style={{ margin: "8px 0" }}>
        图标库：{dir} · {query ? `命中 ${filtered.length} / ` : "共 "}
        {!query && `${icons.length} 个资源`}
        {importing && " · 正在扫描来源目录…"}
      </div>

      <div className="card icon-grid-card" onContextMenu={blankContextMenu}>
        {icons.length === 0 ? (
          <div className="empty-tip">
            <div style={{ fontSize: 13, color: "var(--fg-secondary)", marginBottom: 4 }}>图标库为空</div>
            填写来源目录后点「⇩ 扫描并导入」收集图片；单击多选、双击看大图、右键删除
          </div>
        ) : filtered.length === 0 ? (
          <div className="empty-tip">没有匹配的图标</div>
        ) : (
          <div className="icon-grid">
            {filtered.map((entry) => (
              <IconTile
                key={entry.path}
                entry={entry}
                selected={selectedPaths.has(entry.path)}
                onClick={(e) => tileClick(entry, e)}
                onDoubleClick={() => openPreview(entry)}
                onContextMenu={(e) => tileContextMenu(entry, e)}
              />
            ))}
          </div>
        )}
      </div>

      {/* 右键菜单 */}
      {menu && (
        <div
          className="ctx-menu"
          style={{
            left: Math.min(menu.x, window.innerWidth - 220),
            top: Math.min(menu.y, window.innerHeight - 200),
          }}
          onMouseDown={(e) => e.stopPropagation()}
          onContextMenu={(e) => e.preventDefault()}
        >
          {menu.anchor === null ? (
            <>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  setMenu(null);
                  selectAll();
                }}
              >
                全选（{filtered.length}）
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  setMenu(null);
                  clearSelection();
                }}
              >
                清空选择
              </button>
              <div className="ctx-sep" />
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  setMenu(null);
                  reload();
                }}
              >
                ⟳ 刷新列表
              </button>
            </>
          ) : (
            <>
              <div className="ctx-title">
                {menu.paths.length === 1
                  ? truncate(fileNameOf(byPath.get(menu.anchor)?.rel ?? menu.anchor), 26)
                  : `已选 ${menu.paths.length} 个图标`}
              </div>
              <button
                type="button"
                className="ctx-item"
                disabled={menu.paths.length !== 1}
                onClick={() => {
                  const entry = byPath.get(menu.anchor!);
                  setMenu(null);
                  if (entry) openPreview(entry);
                }}
              >
                🔍 查看大图
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const anchor = menu.anchor!;
                  setMenu(null);
                  reveal(anchor);
                }}
              >
                📂 打开文件位置
              </button>
              <div className="ctx-sep" />
              <button
                type="button"
                className="ctx-item ctx-danger"
                onClick={() => {
                  const paths = menu.paths;
                  setMenu(null);
                  setConfirmPaths(paths);
                }}
              >
                🗑 删除{menu.paths.length > 1 ? `所选 ${menu.paths.length} 个` : "该图标"}
              </button>
            </>
          )}
        </div>
      )}

      {/* 删除确认 */}
      {confirmPaths && (
        <div className="confirm-mask" onClick={() => !deleting && setConfirmPaths(null)}>
          <div className="confirm-box" onClick={(e) => e.stopPropagation()}>
            <div className="confirm-title">删除 {confirmPaths.length} 个图标？</div>
            <div className="hint">文件会从图标库目录直接删除，不可恢复。</div>
            <div className="confirm-list">
              {confirmPaths.slice(0, 6).map((p) => (
                <div key={p} className="confirm-line">
                  {truncate(fileNameOf(byPath.get(p)?.rel ?? p), 40)}
                </div>
              ))}
              {confirmPaths.length > 6 && (
                <div className="confirm-line">… 等共 {confirmPaths.length} 个</div>
              )}
            </div>
            <div className="confirm-actions">
              <button
                type="button"
                className="btn"
                onClick={() => setConfirmPaths(null)}
                disabled={deleting}
              >
                取消
              </button>
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => doDelete(confirmPaths)}
                disabled={deleting}
              >
                {deleting ? "删除中…" : "确认删除"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* 大图浮层 */}
      {previewFull && (
        <div className="icon-overlay" onClick={() => setPreviewFull(null)}>
          <div className="icon-overlay-body" onClick={(e) => e.stopPropagation()}>
            <div className="icon-overlay-toolbar">
              <span className="field-label">{fileNameOf(previewFull.entry.rel)}</span>
              <span className="hint">
                {previewFull.width} × {previewFull.height} · {humanSize(previewFull.entry.bytes)}
              </span>
              <div style={{ flex: 1 }} />
              <button
                type="button"
                className="btn"
                onClick={() => reveal(previewFull.entry.path)}
              >
                打开文件位置
              </button>
              <button type="button" className="btn" onClick={() => setPreviewFull(null)}>
                关闭
              </button>
            </div>
            <div className="icon-overlay-img">
              <img src={previewFull.data_url} alt={previewFull.entry.rel} />
            </div>
            <div className="hint">{previewFull.entry.rel}</div>
          </div>
        </div>
      )}
    </div>
  );
}
