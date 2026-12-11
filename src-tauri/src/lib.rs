use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_fs::{FsExt, OpenOptions};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const SETTINGS: &str = "word/settings.xml";

#[derive(Clone, Copy)]
struct ProcessOptions {
    check_only: bool,
    also_untrack: bool,
    backup: bool,
}

struct ProcessOutcome {
    removed: usize,
    untracked: usize,
    backup_path: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileResult {
    path: String,
    name: String,
    status: String,
    message: String,
    removed: usize,
    untracked: usize,
    backup_path: Option<String>,
}

/// 查找指定本地名称的 XML 元素，兼容任意命名空间前缀。
fn find_element(xml: &str, local: &str) -> Option<(usize, usize)> {
    let bytes = xml.as_bytes();
    let mut from = 0usize;

    while let Some(relative) = xml[from..].find('<') {
        let start = from + relative;
        let mut index = start + 1;
        if index < bytes.len() && bytes[index] == b'/' {
            from = start + 1;
            continue;
        }

        let name_start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric()
                || matches!(bytes[index], b'_' | b':' | b'-' | b'.'))
        {
            index += 1;
        }
        if index == name_start {
            from = start + 1;
            continue;
        }

        let name = &xml[name_start..index];
        if name.rsplit(':').next() != Some(local) {
            from = start + 1;
            continue;
        }

        // 属性值中也可能出现 >，扫描时需要跳过引号。
        let mut quote = 0u8;
        let mut cursor = index;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if quote != 0 {
                if byte == quote {
                    quote = 0;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = byte;
            } else if byte == b'>' {
                break;
            }
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return None;
        }

        let mut content_end = cursor;
        while content_end > index && bytes[content_end - 1].is_ascii_whitespace() {
            content_end -= 1;
        }
        let self_closing = content_end > index && bytes[content_end - 1] == b'/';
        let end = if self_closing {
            cursor + 1
        } else {
            let closing_tag = format!("</{name}>");
            let relative_close = xml.get(cursor + 1..)?.find(&closing_tag)?;
            cursor + 1 + relative_close + closing_tag.len()
        };
        return Some((start, end));
    }
    None
}

fn strip_all(xml: &str, local: &str) -> (String, usize) {
    let mut output = xml.to_string();
    let mut count = 0;
    while let Some((start, end)) = find_element(&output, local) {
        output.replace_range(start..end, "");
        count += 1;
    }
    (output, count)
}

fn backup_path(path: &Path) -> PathBuf {
    let mut value: OsString = path.as_os_str().to_os_string();
    value.push(".bak");
    PathBuf::from(value)
}

fn temp_path(path: &Path) -> PathBuf {
    let mut value: OsString = path.as_os_str().to_os_string();
    value.push(".docx-unprotect.tmp");
    PathBuf::from(value)
}

struct TransformedDocument {
    data: Option<Vec<u8>>,
    removed: usize,
    untracked: usize,
}

/// 仅调整 settings.xml，其余 ZIP 条目的数据与元数据保持不变。
fn transform_document(data: &[u8], options: ProcessOptions) -> Result<TransformedDocument, String> {
    let mut archive = ZipArchive::new(Cursor::new(data))
        .map_err(|error| format!("不是有效的 DOCX/ZIP 文件：{error}"))?;
    let mut entries: Vec<(String, Vec<u8>, SimpleFileOptions)> = Vec::new();
    let mut settings_index = None;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("读取第 {index} 个条目失败：{error}"))?;
        let name = entry.name().to_string();
        let entry_options = entry.options();
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|error| format!("解压条目 {name} 失败：{error}"))?;
        if name == SETTINGS {
            settings_index = Some(entries.len());
        }
        entries.push((name, data, entry_options));
    }

    let index = settings_index.ok_or_else(|| format!("缺少 {SETTINGS}，可能不是标准 DOCX"))?;
    let xml = std::str::from_utf8(&entries[index].1)
        .map_err(|error| format!("{SETTINGS} 不是合法 UTF-8：{error}"))?;
    let (mut new_xml, removed) = strip_all(xml, "documentProtection");
    let untracked = if options.also_untrack {
        let (stripped, count) = strip_all(&new_xml, "trackRevisions");
        new_xml = stripped;
        count
    } else {
        0
    };

    if options.check_only || (removed == 0 && untracked == 0) {
        return Ok(TransformedDocument {
            data: None,
            removed,
            untracked,
        });
    }

    if find_element(&new_xml, "documentProtection").is_some() {
        return Err("保护元素未能完全移除，已中止".to_string());
    }
    entries[index].1 = new_xml.into_bytes();

    let output = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(output);
    for (name, data, entry_options) in &entries {
        writer
            .start_file(name, *entry_options)
            .map_err(|error| format!("写入条目 {name} 失败：{error}"))?;
        writer
            .write_all(data)
            .map_err(|error| format!("写入条目 {name} 内容失败：{error}"))?;
    }
    let output = writer
        .finish()
        .map_err(|error| format!("完成 ZIP 写入失败：{error}"))?;

    Ok(TransformedDocument {
        data: Some(output.into_inner()),
        removed,
        untracked,
    })
}

fn process_document(path: &Path, options: ProcessOptions) -> Result<ProcessOutcome, String> {
    if !path.is_file() {
        return Err("不是有效文件".to_string());
    }

    let original = fs::read(path).map_err(|error| format!("打开失败：{error}"))?;
    let transformed = transform_document(&original, options)?;
    let Some(data) = transformed.data else {
        return Ok(ProcessOutcome {
            removed: transformed.removed,
            untracked: transformed.untracked,
            backup_path: None,
        });
    };

    let saved_backup = if options.backup {
        let destination = backup_path(path);
        fs::write(&destination, &original).map_err(|error| format!("备份失败：{error}"))?;
        Some(destination)
    } else {
        None
    };

    let temporary = temp_path(path);
    fs::write(&temporary, data).map_err(|error| format!("创建临时文件失败：{error}"))?;
    fs::rename(&temporary, path)
        .map_err(|error| format!("替换原文件失败（如已启用，备份仍可用）：{error}"))?;

    Ok(ProcessOutcome {
        removed: transformed.removed,
        untracked: transformed.untracked,
        backup_path: saved_backup,
    })
}

fn process_android_document(
    app: &AppHandle,
    uri: &str,
    options: ProcessOptions,
) -> Result<ProcessOutcome, String> {
    let file_path = tauri_plugin_fs::FilePath::from_str(uri)
        .map_err(|_| "无法识别 Android 文件 URI".to_string())?;
    let original = app
        .fs()
        .read(file_path.clone())
        .map_err(|error| format!("读取所选文档失败：{error}"))?;
    let transformed = transform_document(&original, options)?;
    let Some(data) = transformed.data else {
        return Ok(ProcessOutcome {
            removed: transformed.removed,
            untracked: transformed.untracked,
            backup_path: None,
        });
    };

    let saved_backup = if options.backup {
        let directory = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("获取应用数据目录失败：{error}"))?
            .join("backups");
        fs::create_dir_all(&directory).map_err(|error| format!("创建备份目录失败：{error}"))?;
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "系统时间无效，无法创建备份".to_string())?
            .as_nanos();
        let destination = directory.join(format!("document-{unique}.docx.bak"));
        fs::write(&destination, &original).map_err(|error| format!("备份失败：{error}"))?;
        Some(destination)
    } else {
        None
    };

    let mut write_options = OpenOptions::new();
    write_options
        .read(false)
        .write(true)
        .truncate(true);
    let mut file = app
        .fs()
        .open(file_path, write_options)
        .map_err(|error| format!("所选文档没有写入权限：{error}"))?;
    file.write_all(&data)
        .map_err(|error| format!("写回所选文档失败：{error}"))?;
    file.sync_all()
        .map_err(|error| format!("保存所选文档失败：{error}"))?;

    Ok(ProcessOutcome {
        removed: transformed.removed,
        untracked: transformed.untracked,
        backup_path: saved_backup,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectedDocument {
    path: String,
    name: String,
}

fn process_for_ui(
    app: &AppHandle,
    document: &SelectedDocument,
    options: ProcessOptions,
) -> FileResult {
    let result = if document.path.starts_with("content://") {
        process_android_document(app, &document.path, options)
    } else {
        process_document(Path::new(&document.path), options)
    };

    match result {
        Ok(outcome) => {
            let (status, message) = if options.check_only {
                if outcome.removed > 0 {
                    (
                        "protected",
                        format!("检测到 {} 处限制编辑", outcome.removed),
                    )
                } else {
                    ("unprotected", "未发现限制编辑".to_string())
                }
            } else if outcome.removed > 0 || outcome.untracked > 0 {
                let message = match (outcome.removed, outcome.untracked) {
                    (removed, untracked) if removed > 0 && untracked > 0 => {
                        format!("已移除 {removed} 处限制，并关闭修订跟踪")
                    }
                    (removed, _) if removed > 0 => format!("已移除 {removed} 处限制编辑"),
                    _ => "已关闭修订跟踪".to_string(),
                };
                ("modified", message)
            } else {
                ("unprotected", "无需修改，未发现限制编辑".to_string())
            };

            FileResult {
                path: document.path.clone(),
                name: document.name.clone(),
                status: status.to_string(),
                message,
                removed: outcome.removed,
                untracked: outcome.untracked,
                backup_path: outcome
                    .backup_path
                    .map(|value| value.to_string_lossy().into_owned()),
            }
        }
        Err(error) => FileResult {
            path: document.path.clone(),
            name: document.name.clone(),
            status: "failed".to_string(),
            message: error,
            removed: 0,
            untracked: 0,
            backup_path: None,
        },
    }
}

#[tauri::command]
async fn process_documents(
    app: AppHandle,
    documents: Vec<SelectedDocument>,
    check_only: bool,
    also_untrack: bool,
    backup: bool,
) -> Result<Vec<FileResult>, String> {
    if documents.is_empty() {
        return Err("请先选择 DOCX 文件".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let options = ProcessOptions {
            check_only,
            also_untrack,
            backup,
        };
        documents
            .iter()
            .map(|document| process_for_ui(&app, document, options))
            .collect()
    })
    .await
    .map_err(|error| format!("处理任务中断：{error}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![process_documents])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn strips_namespaced_and_paired_elements() {
        let xml = r#"<w:settings><w14:documentProtection w:edit="readOnly"/><w:trackRevisions></w:trackRevisions><w:other data="a>b"/></w:settings>"#;
        let (without_protection, removed) = strip_all(xml, "documentProtection");
        let (without_tracking, untracked) = strip_all(&without_protection, "trackRevisions");

        assert_eq!(removed, 1);
        assert_eq!(untracked, 1);
        assert_eq!(
            without_tracking,
            r#"<w:settings><w:other data="a>b"/></w:settings>"#
        );
    }

    #[test]
    fn check_preserves_file_and_modify_creates_backup() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be valid")
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("docx-unprotect-{}-{unique}", std::process::id()));
        fs::create_dir_all(&directory).expect("test directory should be created");
        let path = directory.join("protected.docx");
        let settings = r#"<?xml version="1.0" encoding="UTF-8"?><w:settings xmlns:w="urn:test"><w:documentProtection w:edit="readOnly"/><w:trackRevisions/></w:settings>"#;

        let output = File::create(&path).expect("test document should be created");
        let mut writer = ZipWriter::new(output);
        writer
            .start_file(SETTINGS, SimpleFileOptions::default())
            .expect("settings entry should be created");
        writer
            .write_all(settings.as_bytes())
            .expect("settings should be written");
        writer
            .start_file("word/document.xml", SimpleFileOptions::default())
            .expect("document entry should be created");
        writer
            .write_all(b"<w:document/>")
            .expect("document should be written");
        writer.finish().expect("test DOCX should be finalized");
        let original = fs::read(&path).expect("original DOCX should be read");

        let checked = process_document(
            &path,
            ProcessOptions {
                check_only: true,
                also_untrack: false,
                backup: true,
            },
        )
        .expect("check should succeed");
        assert_eq!(checked.removed, 1);
        assert_eq!(fs::read(&path).expect("DOCX should be read"), original);
        assert!(!backup_path(&path).exists());

        let modified = process_document(
            &path,
            ProcessOptions {
                check_only: false,
                also_untrack: true,
                backup: true,
            },
        )
        .expect("modification should succeed");
        assert_eq!(modified.removed, 1);
        assert_eq!(modified.untracked, 1);
        assert_eq!(
            fs::read(backup_path(&path)).expect("backup should be read"),
            original
        );

        let file = File::open(&path).expect("modified DOCX should open");
        let mut archive = ZipArchive::new(file).expect("modified DOCX should be valid");
        let mut new_settings = String::new();
        archive
            .by_name(SETTINGS)
            .expect("settings should exist")
            .read_to_string(&mut new_settings)
            .expect("settings should be readable");
        assert!(!new_settings.contains("documentProtection"));
        assert!(!new_settings.contains("trackRevisions"));
        assert!(new_settings.contains("<w:settings"));

        let invalid_path = directory.join("invalid.docx");
        fs::write(&invalid_path, b"not a zip archive").expect("invalid fixture should be written");
        let invalid_original = fs::read(&invalid_path).expect("invalid fixture should be read");
        let invalid_result = process_document(
            &invalid_path,
            ProcessOptions {
                check_only: false,
                also_untrack: false,
                backup: true,
            },
        );
        assert!(invalid_result.is_err());
        assert_eq!(
            fs::read(&invalid_path).expect("invalid fixture should remain readable"),
            invalid_original
        );
        assert!(!backup_path(&invalid_path).exists());

        fs::remove_dir_all(directory).expect("test directory should be removed");
    }
}
