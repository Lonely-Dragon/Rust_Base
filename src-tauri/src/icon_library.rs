// icon_library.rs — 图标库（移植自 txgxgj，裁剪掉 Unity 资源包解包部分）：
// 把来源目录里的图片资源收集到应用图标库文件夹，供界面网格预览。
// 支持 png / jpg / ico / bmp / gif / webp，内容重复自动去重。

use base64::Engine as _;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// 隐藏子进程控制台窗口（CREATE_NO_WINDOW）
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 可直接解码预览的图片格式。
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "ico", "bmp", "gif", "webp"];

/// 图标库文件夹：放在 exe 同级目录下。
pub fn library_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("icon_library")
}

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
pub struct IconEntry {
    pub path: String,
    /// 相对图标库根目录的路径。
    pub rel: String,
    pub bytes: u64,
}

impl IconEntry {
    #[allow(dead_code)]
    pub fn file_name(&self) -> &str {
        self.rel.rsplit(['\\', '/']).next().unwrap_or(&self.rel)
    }

    #[allow(dead_code)]
    pub fn size_text(&self) -> String {
        human_size(self.bytes)
    }
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 列出图标库里所有可预览的资源。
pub fn list() -> Vec<IconEntry> {
    let root = library_dir();
    let mut out = Vec::new();
    collect(&root, &root, &mut out);
    out.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()));
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<IconEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if is_image(&path) {
            let rel = relative_text(root, &path);
            let bytes = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            out.push(IconEntry {
                path: path.to_string_lossy().to_string(),
                rel,
                bytes,
            });
        }
    }
}

fn relative_text(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('/', "\\")
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub added: usize,
    pub skipped: usize,
    /// 因为图标库里已有同样内容而跳过的数量。
    pub deduped: usize,
    pub failed: usize,
    pub dest: String,
}

impl ImportReport {
    #[allow(dead_code)]
    pub fn summary(&self) -> String {
        format!(
            "新增 {}，已存在 {}，重复跳过 {}，失败 {}",
            self.added, self.skipped, self.deduped, self.failed
        )
    }
}

/// 把来源目录里的图片资源复制进图标库，保持原有的相对目录结构。
/// 内容重复的图片只保留最新的一份。
pub fn import_from(source: &Path) -> anyhow::Result<ImportReport> {
    if !source.is_dir() {
        anyhow::bail!("来源目录不存在：{}", source.display());
    }
    let dest = library_dir();
    std::fs::create_dir_all(&dest)?;

    // 先给「大小相同」的库文件建立内容索引，用来识别重复图片。
    let mut sizes: std::collections::HashSet<u64> = std::collections::HashSet::new();
    collect_source_sizes(source, &mut sizes);
    let mut index: std::collections::HashMap<u64, PathBuf> = std::collections::HashMap::new();
    for entry in list() {
        if !sizes.contains(&entry.bytes) {
            continue;
        }
        if let Some(hash) = content_hash(Path::new(&entry.path)) {
            index.insert(hash, PathBuf::from(&entry.path));
        }
    }

    let mut report = ImportReport {
        added: 0,
        skipped: 0,
        deduped: 0,
        failed: 0,
        dest: dest.to_string_lossy().to_string(),
    };
    copy_tree(source, source, &dest, &mut index, &mut report);
    Ok(report)
}

fn collect_source_sizes(dir: &Path, sizes: &mut std::collections::HashSet<u64>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_source_sizes(&path, sizes);
        } else if is_image(&path) {
            if let Ok(meta) = entry.metadata() {
                sizes.insert(meta.len());
            }
        }
    }
}

fn copy_tree(
    root: &Path,
    dir: &Path,
    dest: &Path,
    index: &mut std::collections::HashMap<u64, PathBuf>,
    report: &mut ImportReport,
) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_tree(root, &path, dest, index, report);
            continue;
        }
        if !is_image(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            report.failed += 1;
            continue;
        };
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let target = dest.join(rel);
        if let Ok(existing) = std::fs::metadata(&target) {
            if existing.len() == meta.len() {
                report.skipped += 1;
                continue;
            }
        }

        // 图标库里已经有内容相同的图片？保留最新的一份。
        if let Some(hash) = content_hash(&path) {
            if let Some(existing) = index.get(&hash).cloned() {
                let source_time = meta.modified().ok();
                let existing_time = std::fs::metadata(&existing).and_then(|m| m.modified()).ok();
                let newer = matches!((source_time, existing_time), (Some(s), Some(e)) if s > e);
                if !newer {
                    report.deduped += 1;
                    continue;
                }
                let _ = std::fs::remove_file(&existing);
                index.remove(&hash);
            }
            index.insert(hash, target.clone());
        }

        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::copy(&path, &target) {
            Ok(_) => report.added += 1,
            Err(_) => report.failed += 1,
        }
    }
}

// ----- 去重 ---------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
pub struct DedupeReport {
    /// 删除的重复文件数。
    pub removed: usize,
    /// 释放的空间（字节）。
    pub bytes: u64,
}

impl DedupeReport {
    #[allow(dead_code)]
    pub fn text(&self) -> String {
        if self.removed == 0 {
            "无重复".to_string()
        } else {
            format!("删除重复 {} 个（{}）", self.removed, human_size(self.bytes))
        }
    }
}

fn content_hash(path: &Path) -> Option<u64> {
    use std::hash::Hasher;
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.write(&buffer[..read]);
    }
    Some(hasher.finish())
}

/// 内容完全相同的图片只保留最新的一个，其余删除。
pub fn dedupe_library() -> DedupeReport {
    use std::collections::HashMap;

    let entries = list();
    let mut by_size: HashMap<u64, Vec<IconEntry>> = HashMap::new();
    for entry in entries {
        by_size.entry(entry.bytes).or_default().push(entry);
    }

    let mut report = DedupeReport::default();
    for (_, group) in by_size {
        // 只有大小相同的文件才可能重复，逐个比对内容。
        if group.len() < 2 {
            continue;
        }
        let mut by_hash: HashMap<u64, Vec<IconEntry>> = HashMap::new();
        for entry in group {
            if let Some(hash) = content_hash(Path::new(&entry.path)) {
                by_hash.entry(hash).or_default().push(entry);
            }
        }
        for (_, mut same) in by_hash {
            if same.len() < 2 {
                continue;
            }
            // 保留修改时间最新的；时间相同就保留路径最短的。
            same.sort_by_key(|entry| {
                let mtime = std::fs::metadata(&entry.path)
                    .and_then(|meta| meta.modified())
                    .ok();
                (std::cmp::Reverse(mtime), entry.rel.len())
            });
            for entry in same.iter().skip(1) {
                if std::fs::remove_file(&entry.path).is_ok() {
                    report.removed += 1;
                    report.bytes += entry.bytes;
                }
            }
        }
    }
    report
}

// ---------- Tauri commands ----------

#[derive(Serialize)]
pub struct IconsPayload {
    pub dir: String,
    pub entries: Vec<IconEntry>,
}

#[derive(Serialize)]
pub struct ImagePayload {
    pub width: u32,
    pub height: u32,
    pub data_url: String,
}

fn encode_png_b64(img: &image::DynamicImage) -> Result<String, String> {
    use image::ImageEncoder;
    let rgba = img.to_rgba8();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png))
        .write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG 编码失败：{e}"))?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

#[tauri::command]
pub fn icons_list() -> IconsPayload {
    let dir = library_dir();
    let _ = std::fs::create_dir_all(&dir);
    IconsPayload {
        dir: dir.to_string_lossy().to_string(),
        entries: list(),
    }
}

#[tauri::command]
pub fn icons_import(source: String) -> Result<ImportReport, String> {
    import_from(Path::new(&source)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn icons_dedupe() -> DedupeReport {
    dedupe_library()
}

/// 缩略图（等比缩到最长边 128，小图保持原尺寸）
#[tauri::command]
pub fn icon_thumb(path: String) -> Result<ImagePayload, String> {
    let img = image::open(&path).map_err(|e| format!("{path}：{e}"))?;
    let (w, h) = (img.width(), img.height());
    let thumb = img.thumbnail(128, 128);
    let data_url = encode_png_b64(&thumb)?;
    Ok(ImagePayload { width: w, height: h, data_url })
}

/// 大图预览（最长边超过 1600 时等比缩小，控制 IPC 体积）
#[tauri::command]
pub fn icon_full(path: String) -> Result<ImagePayload, String> {
    let img = image::open(&path).map_err(|e| format!("{path}：{e}"))?;
    let (w, h) = (img.width(), img.height());
    let shown = if w.max(h) > 1600 { img.thumbnail(1600, 1600) } else { img };
    let data_url = encode_png_b64(&shown)?;
    Ok(ImagePayload { width: w, height: h, data_url })
}

/// 在资源管理器中打开图标库目录（或定位某个文件）
#[tauri::command]
pub fn icons_reveal(path: Option<String>) -> Result<(), String> {
    let target = match path {
        Some(p) => format!("/select,\"{p}\""),
        None => library_dir().to_string_lossy().to_string(),
    };
    let _ = std::fs::create_dir_all(library_dir());
    std::process::Command::new("explorer")
        .creation_flags(CREATE_NO_WINDOW)
        .raw_arg(target)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
