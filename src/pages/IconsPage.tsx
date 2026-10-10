import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  DedupeReportDto,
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

/// 可见时才加载缩略图（对齐 txgxgj 的分帧解码预算思路）
function IconTile({
  entry,
  selected,
  onClick,
}: {
  entry: IconEntryDto;
  selected: boolean;
  onClick: () => void;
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
      className={`icon-tile${selected ? " selected" : ""}`}
      onClick={onClick}
    >
      <span className="icon-thumb">
        {src ? <img src={src} alt={entry.rel} /> : <span className="hint">…</span>}
      </span>
      <span className="icon-name">{truncate(entry.rel.split(/[\\/]/).pop() ?? entry.rel, 13)}</span>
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

/// 图标库页（移植自 txgxgj，去掉 Unity 资源包解包）：
/// 扫描来源目录图片 → 复制入库（内容去重）→ 网格预览 → 大图浮层
export default function IconsPage({ onToast }: Props) {
  const [dir, setDir] = useState("");
  const [icons, setIcons] = useState<IconEntryDto[]>([]);
  const [filter, setFilter] = useState("");
  const [sourceDir, setSourceDir] = useState("");
  const [importing, setImporting] = useState(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [previewFull, setPreviewFull] = useState<(ImagePayload & { entry: IconEntryDto }) | null>(
    null,
  );

  const reload = useCallback(async () => {
    try {
      const payload = await invoke<IconsPayload>("icons_list");
      setDir(payload.dir);
      setIcons(payload.entries);
    } catch (err) {
      onToast("error", `读取图标库失败：${err}`);
    }
  }, [onToast]);

  useEffect(() => {
    reload();
  }, [reload]);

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
    setSelected(entry.path);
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

  const query = filter.trim().toLowerCase();
  const filtered = query
    ? icons.filter((i) => i.rel.toLowerCase().includes(query))
    : icons;

  return (
    <div className="icons-page">
      <div className="page-title-row">
        <span className="page-title">图标库</span>
      </div>
      <p className="hint" style={{ marginBottom: 12 }}>
        「扫描并导入」收集来源目录里的图片资源（png / jpg / ico / bmp / gif / webp）并自动去重；点击缩略图可放大查看。
      </p>

      <div className="icons-toolbar">
        <span className="field-label">来源目录</span>
        <input
          className="count-input grow"
          value={sourceDir}
          onChange={(e) => setSourceDir(e.target.value)}
          placeholder="例如 D:\\Pictures"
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

      <div className="hint" style={{ margin: "8px 0" }}>
        图标库：{dir} · {query ? `命中 ${filtered.length} / ` : "共 "}
        {!query && `${icons.length} 个资源`}
        {importing && " · 正在扫描来源目录…"}
      </div>

      <div className="card icon-grid-card">
        {icons.length === 0 ? (
          <div className="empty-tip">
            <div style={{ fontSize: 13, color: "var(--fg-secondary)", marginBottom: 4 }}>图标库为空</div>
            填写来源目录后点「⇩ 扫描并导入」收集图片；点击缩略图可放大查看
          </div>
        ) : filtered.length === 0 ? (
          <div className="empty-tip">没有匹配的图标</div>
        ) : (
          <div className="icon-grid">
            {filtered.map((entry) => (
              <IconTile
                key={entry.path}
                entry={entry}
                selected={selected === entry.path}
                onClick={() => openPreview(entry)}
              />
            ))}
          </div>
        )}
      </div>

      {/* 大图浮层 */}
      {previewFull && (
        <div className="icon-overlay" onClick={() => setPreviewFull(null)}>
          <div className="icon-overlay-body" onClick={(e) => e.stopPropagation()}>
            <div className="icon-overlay-toolbar">
              <span className="field-label">{previewFull.entry.rel.split(/[\\/]/).pop()}</span>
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
