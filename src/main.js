const { invoke } = window.__TAURI__.core;
const { open } = window.__TAURI__.dialog;
const { listen } = window.__TAURI__.event;

const elements = {
  selectFiles: document.querySelector("#select-files"),
  selectEmpty: document.querySelector("#select-empty"),
  emptyState: document.querySelector("#empty-state"),
  dropZone: document.querySelector("#drop-zone"),
  filePanel: document.querySelector("#file-panel"),
  fileList: document.querySelector("#file-list"),
  fileCount: document.querySelector("#file-count"),
  clearFiles: document.querySelector("#clear-files"),
  fileTemplate: document.querySelector("#file-item-template"),
  alsoUntrack: document.querySelector("#also-untrack"),
  checkButton: document.querySelector("#check-button"),
  processButton: document.querySelector("#process-button"),
  processLabel: document.querySelector("#process-label"),
  selectionSummary: document.querySelector("#selection-summary"),
  notice: document.querySelector("#notice"),
};

const statusLabels = {
  ready: "待处理",
  processing: "处理中",
  modified: "已保存",
  skipped: "无需处理",
  protected: "有限制",
  unprotected: "无限制",
  failed: "失败",
};

const state = {
  files: [],
  processing: false,
  lastMode: null,
};

function fileName(path) {
  if (path.startsWith("content://")) {
    try {
      const decoded = decodeURIComponent(path);
      return decoded.split(/[:\\/]/).pop() || "已选择的 DOCX 文件";
    } catch {
      return "已选择的 DOCX 文件";
    }
  }
  return path.split(/[\\/]/).pop() || path;
}

function isDocxPath(path) {
  return path.startsWith("content://") || /\.docx$/i.test(path);
}

function normalizedPath(path) {
  return /^[A-Za-z]:[\\/]/.test(path) ? path.replace(/\//g, "\\").toLowerCase() : path;
}

function showNotice(message, type = "success") {
  elements.notice.textContent = message;
  elements.notice.dataset.type = type;
  elements.notice.hidden = false;
}

function hideNotice() {
  elements.notice.hidden = true;
  elements.notice.textContent = "";
  delete elements.notice.dataset.type;
}

function renderFiles() {
  elements.fileList.replaceChildren();
  elements.filePanel.hidden = state.files.length === 0;
  elements.emptyState.hidden = state.files.length > 0;
  elements.fileCount.textContent = String(state.files.length);

  for (const file of state.files) {
    const item = elements.fileTemplate.content.firstElementChild.cloneNode(true);
    item.dataset.path = file.path;
    item.dataset.status = file.status;

    const name = item.querySelector(".file-name");
    name.textContent = file.name;
    name.title = file.name;

    const path = item.querySelector(".file-path");
    path.textContent = file.path;
    path.title = file.path;

    const badge = item.querySelector(".status-badge");
    badge.textContent = statusLabels[file.status] || "待处理";
    badge.dataset.status = file.status;

    const message = item.querySelector(".file-message");
    const outputLocation = file.output?.path.startsWith("content://")
      ? file.output.name
      : file.output?.path;
    message.textContent = outputLocation
      ? `副本：${outputLocation}`
      : ["ready", "skipped"].includes(file.status) ? "" : file.message;
    message.title = message.textContent;

    const removeButton = item.querySelector(".remove-file");
    removeButton.disabled = state.processing;
    removeButton.setAttribute("aria-label", `移除 ${file.name}`);
    elements.fileList.append(item);
  }
}

function updateSummary() {
  elements.selectionSummary.hidden = Boolean(state.lastMode) && !state.processing;
  if (state.processing) {
    elements.selectionSummary.textContent = `正在处理 ${state.files.length} 个文件`;
    return;
  }

  if (state.files.length === 0) {
    elements.selectionSummary.textContent = "尚未选择文件";
  } else {
    elements.selectionSummary.textContent = `已选择 ${state.files.length} 个 DOCX 文件`;
  }

}

function renderControls() {
  const noFiles = state.files.length === 0;
  elements.selectFiles.disabled = state.processing;
  elements.selectEmpty.disabled = state.processing;
  elements.clearFiles.hidden = noFiles;
  elements.clearFiles.disabled = state.processing;
  elements.checkButton.disabled = noFiles || state.processing;
  elements.processButton.disabled = noFiles || state.processing;
  elements.alsoUntrack.disabled = state.processing;
  elements.processButton.classList.toggle("is-loading", state.processing);
  elements.processLabel.textContent = state.processing ? "正在处理…" : "生成解锁副本";
  updateSummary();
}

function render() {
  renderFiles();
  renderControls();
}

function addFiles(paths) {
  const existing = new Set(state.files.map((file) => normalizedPath(file.path)));
  let rejected = 0;
  let duplicates = 0;
  let added = 0;

  for (const path of paths) {
    if (!isDocxPath(path)) {
      rejected += 1;
      continue;
    }
    const key = normalizedPath(path);
    if (existing.has(key)) {
      duplicates += 1;
      continue;
    }
    existing.add(key);
    state.files.push({
      path,
      name: fileName(path),
      status: "ready",
      message: "等待处理",
      output: null,
    });
    added += 1;
  }

  if (added > 0) {
    state.lastMode = null;
    hideNotice();
  }
  if (rejected > 0 || duplicates > 0) {
    const details = [];
    if (rejected > 0) details.push(`${rejected} 个非 DOCX 文件已跳过`);
    if (duplicates > 0) details.push(`${duplicates} 个重复文件已跳过`);
    showNotice(details.join("，"), "warning");
  }
  render();
}

async function selectFiles() {
  if (state.processing) return;
  try {
    const selected = await open({
      title: "选择需要处理的 Word 文档",
      multiple: true,
      directory: false,
      filters: [{ name: "Word 文档", extensions: ["docx"] }],
    });
    if (selected) addFiles(selected);
  } catch (error) {
    showNotice(`无法打开文件选择器：${String(error)}`, "error");
  }
}

async function processFiles(checkOnly) {
  if (state.processing || state.files.length === 0) return;

  state.processing = true;
  renderControls();

  try {
    const outputDirectory = checkOnly ? null : await invoke("select_output_directory");
    if (!checkOnly && outputDirectory === null) return;

    state.lastMode = null;
    hideNotice();
    for (const file of state.files) {
      file.status = "processing";
      file.message = checkOnly ? "正在检测文档保护设置…" : "正在生成解锁副本…";
      file.output = null;
    }
    render();

    const results = await invoke("process_documents", {
      documents: state.files.map((file) => ({
        path: file.path,
        name: file.name,
      })),
      checkOnly,
      alsoUntrack: elements.alsoUntrack.checked,
      outputDirectory,
    });
    state.files = results;
    state.lastMode = checkOnly ? "check" : "process";

    const failed = results.filter((file) => file.status === "failed").length;
    if (checkOnly) {
      const protectedCount = results.filter((file) => file.status === "protected").length;
      if (failed > 0) {
        showNotice(`检测完成，但有 ${failed} 个文件失败。请查看文件列表中的具体原因。`, "error");
      } else if (protectedCount > 0) {
        showNotice(`检测到 ${protectedCount} 个文件有限制编辑，可点击“生成解锁副本”进行处理。`, "warning");
      } else {
        showNotice("检测完成，所选文件均未发现限制编辑。", "success");
      }
    } else {
      const modified = results.filter((file) => file.status === "modified").length;
      const unchanged = results.filter((file) => file.status === "skipped").length;
      if (failed > 0) {
        showNotice(`处理完成：${modified} 个已保存，${unchanged} 个无需处理，${failed} 个失败。`, modified + unchanged > 0 ? "warning" : "error");
      } else if (modified > 0) {
        showNotice(`处理完成：${modified} 个文件已保存，${unchanged} 个无需修改。`, "success");
      } else {
        showNotice("所选文件均无需处理，未生成副本。", "success");
      }
    }
  } catch (error) {
    state.lastMode = null;
    for (const file of state.files.filter((item) => item.status === "processing")) {
      file.status = "ready";
      file.message = "等待重新处理";
    }
    showNotice(`处理失败：${String(error)}`, "error");
  } finally {
    state.processing = false;
    render();
  }
}

elements.selectFiles.addEventListener("click", selectFiles);
elements.selectEmpty.addEventListener("click", selectFiles);
elements.checkButton.addEventListener("click", () => processFiles(true));
elements.processButton.addEventListener("click", () => processFiles(false));
elements.clearFiles.addEventListener("click", () => {
  state.files = [];
  state.lastMode = null;
  hideNotice();
  render();
});

elements.fileList.addEventListener("click", (event) => {
  const button = event.target.closest(".remove-file");
  if (!button || state.processing) return;
  const item = button.closest(".file-item");
  const key = normalizedPath(item.dataset.path);
  state.files = state.files.filter((file) => normalizedPath(file.path) !== key);
  state.lastMode = null;
  hideNotice();
  render();
});

// Tauri 原生拖放事件可提供本地绝对路径，浏览器自身则不提供。
listen("tauri://drag-enter", () => {
  if (!state.processing) elements.dropZone.classList.add("dragging");
});
listen("tauri://drag-over", () => {
  if (!state.processing) elements.dropZone.classList.add("dragging");
});
listen("tauri://drag-leave", () => {
  elements.dropZone.classList.remove("dragging");
});
listen("tauri://drag-drop", (event) => {
  elements.dropZone.classList.remove("dragging");
  if (!state.processing) addFiles(event.payload.paths || []);
});
window.addEventListener("dragover", (event) => event.preventDefault());
window.addEventListener("drop", (event) => event.preventDefault());

const mobile = /Android|iPhone|iPad/i.test(navigator.userAgent);
if (mobile) {
  document.querySelector("#empty-title").textContent = "选择要处理的 DOCX 文件";
} else if (window.__TAURI__.window) {
  const appWindow = window.__TAURI__.window.getCurrentWindow();
  document.querySelector("#window-controls").hidden = false;
  const actions = {
    "window-minimize": () => appWindow.minimize(),
    "window-maximize": () => appWindow.toggleMaximize(),
    "window-close": () => appWindow.close(),
  };
  for (const [id, action] of Object.entries(actions)) {
    document.getElementById(id).addEventListener("click", () => {
      action().catch((error) => showNotice(`窗口操作失败：${String(error)}`, "error"));
    });
  }
}

render();
