mod legacy_doc;

use std::fs::{self, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
#[cfg(target_os = "android")]
use tauri::Manager;
use tauri::ipc::Channel;
#[cfg(target_os = "android")]
use tauri_plugin_fs::FsExt;
use zip::{ZipArchive, ZipWriter};

const SETTINGS: &str = "word/settings.xml";

#[derive(Clone, Copy)]
struct ProcessOptions {
    check_only: bool,
    also_untrack: bool,
}

struct ProcessOutcome {
    removed: usize,
    untracked: usize,
    output: Option<OutputFile>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileResult {
    path: String,
    name: String,
    status: String,
    message: String,
    removed: usize,
    untracked: usize,
    output: Option<OutputFile>,
}

#[derive(Clone, Serialize, Deserialize)]
struct OutputFile {
    name: String,
    path: String,
}

fn word_namespace(namespace: &quick_xml::name::ResolveResult<'_>) -> bool {
    use quick_xml::name::{Namespace, ResolveResult};
    matches!(
        namespace,
        ResolveResult::Bound(Namespace(
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                | "http://purl.oclc.org/ooxml/wordprocessingml/main"
        ))
    )
}

/// Preserve the original XML bytes outside the settings we remove.
fn edit_settings(xml: &str, also_untrack: bool) -> Result<(String, usize, usize), String> {
    use quick_xml::{NsReader, events::Event};

    let mut reader = NsReader::from_str(xml);
    let mut depth = 0;
    let mut has_root = false;
    let mut open_removal = None;
    let mut ranges = Vec::new();
    let mut removed = 0;
    let mut untracked = 0;

    loop {
        let start = reader.buffer_position() as usize;
        let (namespace, event) = reader
            .read_resolved_event()
            .map_err(|error| error.to_string())?;
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                let is_word = word_namespace(&namespace);
                if depth == 0 {
                    if has_root || !is_word || tag.local_name().as_ref() != "settings" {
                        return Err("找不到有效的 Word 设置根元素".into());
                    }
                    has_root = true;
                } else if depth == 1 && is_word {
                    let (attribute, default, count) = match tag.local_name().as_ref() {
                        "documentProtection" => ("enforcement", false, &mut removed),
                        "trackRevisions" if also_untrack => ("val", true, &mut untracked),
                        _ => ("", false, &mut removed),
                    };
                    if !attribute.is_empty() {
                        let mut enabled = default;
                        for item in tag.attributes() {
                            let item = item.map_err(|error| error.to_string())?;
                            let (ns, local) = reader.resolver().resolve_attribute(item.key);
                            if word_namespace(&ns) && local.as_ref() == attribute {
                                let value = item
                                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .map_err(|error| error.to_string())?;
                                enabled = !matches!(value.as_ref(), "0" | "false" | "off");
                            }
                        }
                        if enabled {
                            *count += 1;
                            if matches!(event, Event::Empty(_)) {
                                ranges.push(start..reader.buffer_position() as usize);
                            } else {
                                open_removal = Some(start);
                            }
                        }
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
            }
            Event::End(_) => {
                depth -= 1;
                if depth == 1
                    && let Some(start) = open_removal.take()
                {
                    ranges.push(start..reader.buffer_position() as usize);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !has_root || depth != 0 {
        return Err("Word 设置 XML 不完整".into());
    }

    let mut output = xml.to_owned();
    for range in ranges.into_iter().rev() {
        output.replace_range(range, "");
    }
    Ok((output, removed, untracked))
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
    let mut settings = String::new();
    let settings_index = match archive.index_for_name(SETTINGS) {
        Some(index) => index,
        None if archive.index_for_name("word/document.xml").is_some() => {
            return Ok(TransformedDocument {
                data: None,
                removed: 0,
                untracked: 0,
            });
        }
        None => return Err("找不到 Word 文档内容".into()),
    };
    archive
        .by_index(settings_index)
        .map_err(|error| format!("读取 {SETTINGS} 失败：{error}"))?
        .read_to_string(&mut settings)
        .map_err(|error| format!("读取 {SETTINGS} 失败：{error}"))?;
    let (new_xml, removed, untracked) =
        edit_settings(&settings, options.also_untrack && !options.check_only)
            .map_err(|error| format!("文档设置 XML 无效：{error}"))?;

    if options.check_only || (removed == 0 && untracked == 0) {
        return Ok(TransformedDocument {
            data: None,
            removed,
            untracked,
        });
    }

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        if index == settings_index {
            let entry = archive
                .by_index(index)
                .map_err(|error| format!("读取 {SETTINGS} 失败：{error}"))?;
            writer
                .start_file(SETTINGS, entry.options())
                .map_err(|error| format!("写入 {SETTINGS} 失败：{error}"))?;
            writer
                .write_all(new_xml.as_bytes())
                .map_err(|error| format!("写入 {SETTINGS} 失败：{error}"))?;
        } else {
            let entry = archive
                .by_index_raw(index)
                .map_err(|error| format!("读取第 {index} 个条目失败：{error}"))?;
            writer
                .raw_copy_file(entry)
                .map_err(|error| format!("复制第 {index} 个条目失败：{error}"))?;
        }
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

fn output_stem(name: &str) -> String {
    let filename = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|stem| stem.to_str());
    let cleaned: String = stem
        .unwrap_or("文档")
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{}-已解锁", cleaned.trim_end_matches([' ', '.']))
}

#[cfg_attr(target_os = "android", allow(dead_code))]
fn write_desktop_copy(
    directory: &Path,
    stem: &str,
    extension: &str,
    data: &[u8],
) -> Result<OutputFile, String> {
    for number in 1.. {
        let name = if number == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} ({number}).{extension}")
        };
        let target = directory.join(&name);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) if target.is_dir() => continue,
            Err(error) => return Err(format!("创建副本失败：{error}")),
        };
        let result = file.write_all(data).and_then(|_| file.sync_all());
        drop(file);
        if let Err(error) = result {
            return match fs::remove_file(&target) {
                Ok(()) => Err(format!("保存副本失败：{error}")),
                Err(cleanup) => Err(format!(
                    "保存副本失败：{error}。无法移除未完成的副本 {name}：{cleanup}"
                )),
            };
        }
        return Ok(OutputFile {
            name,
            path: target.to_string_lossy().into_owned(),
        });
    }
    unreachable!()
}

#[cfg(target_os = "android")]
struct AndroidOutput(tauri::plugin::PluginHandle<tauri::Wry>);

#[tauri::command]
async fn select_output_directory(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        #[derive(Deserialize)]
        struct Selection {
            path: Option<String>,
        }
        app.state::<AndroidOutput>()
            .0
            .run_mobile_plugin_async::<Selection>("pickDirectory", ())
            .await
            .map(|selection| selection.path)
            .map_err(|error| error.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_dialog::DialogExt;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        app.dialog()
            .file()
            .set_title("选择解锁副本的输出文件夹")
            .pick_folder(move |folder| {
                let _ = send.send(folder.map(|folder| folder.to_string()));
            });
        tauri::async_runtime::spawn_blocking(move || receive.recv())
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    }
}

fn read_document(_app: &AppHandle, path: &str) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "android")]
    if path.starts_with("content://") {
        let file_path: tauri_plugin_fs::FilePath = path
            .parse()
            .map_err(|_| "无法识别 Android 文件 URI".to_string())?;
        return _app
            .fs()
            .read(file_path)
            .map_err(|error| format!("读取所选文档失败：{error}"));
    }
    fs::read(path).map_err(|error| format!("打开失败：{error}"))
}

#[cfg(target_os = "android")]
fn write_android_copy(
    app: &AppHandle,
    tree: &str,
    document: &SelectedDocument,
    extension: &str,
    data: &[u8],
) -> Result<OutputFile, String> {
    let plugin = &app.state::<AndroidOutput>().inner().0;
    #[derive(Deserialize)]
    struct DocumentName {
        name: Option<String>,
    }
    let source_name = if document.path.starts_with("content://") {
        plugin
            .run_mobile_plugin::<DocumentName>(
                "documentName",
                serde_json::json!({ "uri": document.path }),
            )
            .ok()
            .and_then(|response| response.name)
    } else {
        None
    };
    let output: OutputFile = plugin
        .run_mobile_plugin(
            "createCopy",
            serde_json::json!({
                "tree": tree,
                "extension": extension,
                "stem": output_stem(source_name.as_deref().unwrap_or(&document.name)),
            }),
        )
        .map_err(|error| format!("创建副本失败：{error}"))?;

    let write = || -> Result<(), String> {
        let path: tauri_plugin_fs::FilePath = output
            .path
            .parse()
            .map_err(|_| "无法识别副本 URI".to_string())?;
        let mut options = tauri_plugin_fs::OpenOptions::new();
        options.read(false).write(true);
        let mut file = app
            .fs()
            .open(path, options)
            .map_err(|error| error.to_string())?;
        file.write_all(data).map_err(|error| error.to_string())
    };
    if let Err(error) = write() {
        return match plugin
            .run_mobile_plugin::<()>("deleteCopy", serde_json::json!({ "uri": output.path }))
        {
            Ok(()) => Err(format!("保存副本失败：{error}")),
            Err(cleanup) => Err(format!(
                "保存副本失败：{error}。无法移除未完成的副本 {}：{cleanup}",
                output.name
            )),
        };
    }
    Ok(output)
}

#[derive(Deserialize)]
struct SelectedDocument {
    path: String,
    name: String,
}

fn process_batch(
    documents: &[SelectedDocument],
    options: ProcessOptions,
    read: impl Fn(&str) -> Result<Vec<u8>, String>,
    save: impl Fn(&SelectedDocument, &str, &[u8]) -> Result<OutputFile, String>,
    mut on_result: impl FnMut(usize, &FileResult),
) -> Vec<FileResult> {
    documents
        .iter()
        .enumerate()
        .map(|(index, document)| {
            let result = read(&document.path).and_then(|data| {
                let (extension, transformed) = if data.starts_with(legacy_doc::SIGNATURE) {
                    ("doc", legacy_doc::transform(data, options)?)
                } else {
                    ("docx", transform_document(&data, options)?)
                };
                let output = transformed
                    .data
                    .as_deref()
                    .map(|data| save(document, extension, data))
                    .transpose()?;
                Ok(ProcessOutcome {
                    removed: transformed.removed,
                    untracked: transformed.untracked,
                    output,
                })
            });
            let result = file_result(document, options, result);
            on_result(index, &result);
            result
        })
        .collect()
}

fn file_result(
    document: &SelectedDocument,
    options: ProcessOptions,
    result: Result<ProcessOutcome, String>,
) -> FileResult {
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
                ("skipped", "无需处理".to_string())
            };

            FileResult {
                path: document.path.clone(),
                name: document.name.clone(),
                status: status.to_string(),
                message,
                removed: outcome.removed,
                untracked: outcome.untracked,
                output: outcome.output,
            }
        }
        Err(error) => FileResult {
            path: document.path.clone(),
            name: document.name.clone(),
            status: "failed".to_string(),
            message: error,
            removed: 0,
            untracked: 0,
            output: None,
        },
    }
}

#[tauri::command]
async fn process_documents(
    app: AppHandle,
    documents: Vec<SelectedDocument>,
    check_only: bool,
    also_untrack: bool,
    output_directory: Option<String>,
    on_result: Channel<(usize, FileResult)>,
) -> Result<Vec<FileResult>, String> {
    if documents.is_empty() {
        return Err("请先选择 DOCX 文件".to_string());
    }

    if !check_only && output_directory.is_none() {
        return Err("请选择输出文件夹".into());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let options = ProcessOptions {
            check_only,
            also_untrack,
        };
        process_batch(
            &documents,
            options,
            |path| read_document(&app, path),
            |document, extension, data| {
                let directory = output_directory.as_deref().ok_or("请选择输出文件夹")?;
                #[cfg(target_os = "android")]
                return write_android_copy(&app, directory, document, extension, data);
                #[cfg(not(target_os = "android"))]
                write_desktop_copy(
                    Path::new(directory),
                    &output_stem(&document.name),
                    extension,
                    data,
                )
            },
            |index, result| {
                // Losing progress delivery must not interrupt file processing.
                let _ = on_result.send((index, result.clone()));
            },
        )
    })
    .await
    .map_err(|error| format!("处理任务中断：{error}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(
        tauri::plugin::Builder::<_, ()>::new("android-output")
            .setup(|app, api| {
                app.manage(AndroidOutput(api.register_android_plugin(
                    "unicom.studio.docx.unprotect",
                    "OutputPlugin",
                )?));
                Ok(())
            })
            .build(),
    );

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            process_documents,
            select_output_directory
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zip::write::SimpleFileOptions;

    const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const BODY: &[u8] = b"<w:document/>";

    fn settings(contents: &str) -> String {
        format!(
            r#"<w:settings xmlns:w="{WORD_NS}" xmlns:other="urn:other">{contents}</w:settings>"#
        )
    }

    fn docx(contents: Option<&str>) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("word/document.xml", options).unwrap();
        writer.write_all(BODY).unwrap();
        if let Some(contents) = contents {
            writer.start_file(SETTINGS, options).unwrap();
            writer.write_all(settings(contents).as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn removes_enabled_word_settings_only() {
        let retained = r#"<!-- <w:documentProtection w:enforcement="1"/> --><other:documentProtection/><w:documentProtection w:enforcement="0"/><w:other data="a>b"/>"#;
        let xml = settings(&format!(
            r#"{retained}<w:documentProtection w:enforcement="true"></w:documentProtection><w:trackRevisions/>"#
        ));
        let (output, removed, untracked) = edit_settings(&xml, true).unwrap();
        assert_eq!((removed, untracked), (1, 1));
        assert_eq!(output, settings(retained));
        let disabled_tracking = settings(r#"<w:trackRevisions w:val="off"/>"#);
        assert_eq!(
            edit_settings(&disabled_tracking, true).unwrap(),
            (disabled_tracking, 0, 0)
        );
        assert!(edit_settings(&xml[..xml.len() - "</w:settings>".len()], true).is_err());
    }

    #[test]
    fn batch_exports_only_changes_and_continues_after_failures() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("docx-unprotect-{}-{unique}", std::process::id()));
        fs::create_dir(&directory).unwrap();

        let protected = docx(Some(
            r#"<w:documentProtection w:edit="readOnly" w:enforcement="1"/>"#,
        ));
        let unchanged = docx(Some(r#"<w:documentProtection w:enforcement="0"/>"#));
        let tracking = docx(Some("<w:trackRevisions/>"));
        let no_settings = docx(None);
        let mut dop = vec![0; 84];
        dop[6] = 0x10;
        let legacy = legacy_doc::tests::fixture(false, 0, dop);
        let paths = [
            "first",
            "bad",
            "unchanged",
            "missing-settings",
            "write-failure",
            "second",
            "tracking",
            "legacy",
        ];
        let documents: Vec<_> = paths
            .iter()
            .map(|path| SelectedDocument {
                path: (*path).into(),
                name: if *path == "legacy" {
                    "报告.DOC"
                } else if *path == "tracking" {
                    "修订.docx"
                } else {
                    "报告.docx"
                }
                .into(),
            })
            .collect();
        for (path, data) in paths.iter().zip([
            &protected[..],
            &b"invalid"[..],
            &unchanged,
            &no_settings,
            &protected,
            &protected,
            &tracking,
            &legacy,
        ]) {
            fs::write(directory.join(path), data).unwrap();
        }
        let read = |path: &str| fs::read(directory.join(path)).map_err(|error| error.to_string());
        let existing = directory.join("报告-已解锁.docx");
        fs::write(&existing, b"existing").unwrap();

        let detected = process_batch(
            &documents,
            ProcessOptions {
                check_only: true,
                also_untrack: true,
            },
            read,
            |_, _, _| panic!("detection must never save"),
            |_, _| {},
        );
        assert_eq!(detected[0].status, "protected");
        assert_eq!(detected[1].status, "failed");
        assert_eq!(detected[2].status, "unprotected");
        assert_eq!(detected[3].status, "unprotected");
        assert_eq!(detected[7].status, "protected");

        let delivered = std::cell::RefCell::new(Vec::new());
        let results = process_batch(
            &documents,
            ProcessOptions {
                check_only: false,
                also_untrack: true,
            },
            |path| {
                let index = paths
                    .iter()
                    .position(|candidate| *candidate == path)
                    .unwrap();
                assert_eq!(delivered.borrow().len(), index);
                read(path)
            },
            |document, extension, data| {
                if document.path == "write-failure" {
                    return Err("injected write failure".into());
                }
                write_desktop_copy(&directory, &output_stem(&document.name), extension, data)
            },
            |index, result| {
                assert_eq!(result.path, paths[index]);
                delivered.borrow_mut().push(result.clone());
            },
        );
        assert_eq!(
            results
                .iter()
                .map(|result| result.status.as_str())
                .collect::<Vec<_>>(),
            [
                "modified", "failed", "skipped", "skipped", "failed", "modified", "modified",
                "modified"
            ]
        );
        let delivered = delivered.into_inner();
        assert_eq!(delivered.len(), paths.len());
        assert_eq!(delivered[1].status, "failed");
        assert!(delivered[1].message.contains("不是有效的 DOCX"));
        assert_eq!(delivered[4].message, "injected write failure");
        assert_eq!(delivered[5].status, "modified");
        assert_eq!(
            results[0].output.as_ref().unwrap().name,
            "报告-已解锁 (2).docx"
        );
        assert_eq!(
            results[5].output.as_ref().unwrap().name,
            "报告-已解锁 (3).docx"
        );
        assert_eq!(results[6].output.as_ref().unwrap().name, "修订-已解锁.docx");
        assert_eq!(fs::read(existing).unwrap(), b"existing");
        assert_eq!(fs::read(directory.join("first")).unwrap(), protected);
        assert_eq!(fs::read(directory.join("second")).unwrap(), protected);
        assert_eq!(fs::read(directory.join("tracking")).unwrap(), tracking);
        assert_eq!(fs::read(directory.join("legacy")).unwrap(), legacy);
        let legacy_output = results[7].output.as_ref().unwrap();
        assert_eq!(legacy_output.name, "报告-已解锁.doc");
        assert_eq!(
            fs::read(&legacy_output.path).unwrap(),
            legacy_doc::tests::fixture(false, 0, vec![0; 84])
        );
        assert_eq!(fs::read_dir(&directory).unwrap().count(), paths.len() + 5);

        for index in [0, 5, 6] {
            let output = results[index].output.as_ref().unwrap();
            let mut archive = ZipArchive::new(fs::File::open(&output.path).unwrap()).unwrap();
            let mut xml = String::new();
            archive
                .by_name(SETTINGS)
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            assert_eq!(xml, settings(""));
            let mut body = Vec::new();
            archive
                .by_name("word/document.xml")
                .unwrap()
                .read_to_end(&mut body)
                .unwrap();
            assert_eq!(body, BODY);
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
