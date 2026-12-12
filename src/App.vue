<script setup>
import { computed, onMounted, onUnmounted, reactive } from "vue";
import { CloseOutlined, FileWordOutlined, FolderOpenOutlined, PlusOutlined, SearchOutlined, UnlockOutlined } from "@ant-design/icons-vue";
import Alert from "ant-design-vue/es/alert";
import Badge from "ant-design-vue/es/badge";
import Button from "ant-design-vue/es/button";
import Card from "ant-design-vue/es/card";
import Col from "ant-design-vue/es/col";
import ConfigProvider from "ant-design-vue/es/config-provider";
import Empty from "ant-design-vue/es/empty";
import Flex from "ant-design-vue/es/flex";
import Layout from "ant-design-vue/es/layout";
import List from "ant-design-vue/es/list";
import Progress from "ant-design-vue/es/progress";
import Row from "ant-design-vue/es/row";
import Space from "ant-design-vue/es/space";
import Switch from "ant-design-vue/es/switch";
import Tag from "ant-design-vue/es/tag";
import Typography from "ant-design-vue/es/typography";
import theme from "ant-design-vue/es/theme";
import zhCN from "ant-design-vue/es/locale/zh_CN";
import { useTheme } from "./theme.js";
import AppTitlebar from "./AppTitlebar.vue";

const { Channel, invoke } = window.__TAURI__.core;
const { open } = window.__TAURI__.dialog;
const { listen } = window.__TAURI__.event;

const statusLabels = {
  ready: "待处理",
  processing: "处理中",
  modified: "已保存",
  skipped: "无需处理",
  protected: "有限制",
  unprotected: "无限制",
  failed: "失败",
};

const { preference, dark } = useTheme();
const appTheme = computed(() => ({
  algorithm: dark.value ? theme.darkAlgorithm : theme.defaultAlgorithm,
  token: { colorPrimary: dark.value ? "#26664f" : "#155840" },
  components: {
    Tag: dark.value ? { colorError: "#ff7875", colorInfo: "#69b1ff" } : {
      colorSuccess: "#275f34",
      colorError: "#a42b2b",
      colorWarning: "#7a4d0e",
      colorInfo: "#245c9f",
    },
  },
}));
const statusColors = {
  processing: "processing",
  modified: "success",
  protected: "warning",
  unprotected: "success",
  failed: "error",
};

const mobile = /Android|iPhone|iPad/i.test(navigator.userAgent);
const state = reactive({
  files: [],
  alsoUntrack: false,
  processing: false,
  dragging: false,
  action: null,
  completed: null,
  latestFailure: null,
  notice: null,
});

function fileName(path) {
  if (path.startsWith("content://")) {
    try {
      const decoded = decodeURIComponent(path);
      return decoded.split(/[:\\/]/).pop() || "已选择的 Word 文档";
    } catch {
      return "已选择的 Word 文档";
    }
  }
  return path.split(/[\\/]/).pop() || path;
}

function isWordPath(path) {
  return path.startsWith("content://") || /\.docx?$/i.test(path);
}

function normalizedPath(path) {
  return /^[A-Za-z]:[\\/]/.test(path) ? path.replace(/\//g, "\\").toLowerCase() : path;
}

function showNotice(message, type = "success") {
  state.notice = { message, type };
}

function hideNotice() {
  state.notice = null;
}

function fileMessage(file) {
  if (file.output) {
    const location = file.output.path.startsWith("content://") ? file.output.name : file.output.path;
    return `副本：${location}`;
  }
  return ["ready", "skipped"].includes(file.status) ? "" : file.message;
}

function addFiles(paths) {
  const existing = new Set(state.files.map((file) => normalizedPath(file.path)));
  let rejected = 0;
  let duplicates = 0;
  let added = 0;

  for (const path of paths) {
    if (!isWordPath(path)) {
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
    state.completed = null;
    hideNotice();
  }
  if (rejected > 0 || duplicates > 0) {
    const details = [];
    if (rejected > 0) details.push(`${rejected} 个非 DOC 或 DOCX 文件已跳过`);
    if (duplicates > 0) details.push(`${duplicates} 个重复文件已跳过`);
    showNotice(details.join("，"), "warning");
  }
}

async function selectFiles() {
  if (state.processing) return;
  try {
    const selected = await open({
      title: "选择需要处理的 Word 文档",
      multiple: true,
      directory: false,
      filters: [{ name: "Word 文档", extensions: ["doc", "docx"] }],
    });
    if (selected && !state.processing) addFiles(selected);
  } catch (error) {
    showNotice(`无法打开文件选择器：${String(error)}`, "error");
  }
}

async function processFiles(checkOnly) {
  if (state.processing || state.files.length === 0) return;

  state.processing = true;
  state.action = checkOnly ? "check" : "process";

  try {
    const outputDirectory = checkOnly ? null : await invoke("select_output_directory");
    if (!checkOnly && outputDirectory === null) return;

    hideNotice();
    state.completed = 0;
    state.latestFailure = null;
    for (const file of state.files) {
      file.status = "ready";
      file.message = "";
      file.output = null;
    }
    const processingMessage = checkOnly ? "正在检测文档保护设置…" : "正在生成解锁副本…";
    state.files[0].status = "processing";
    state.files[0].message = processingMessage;

    const onResult = new Channel();
    let results;
    onResult.onmessage = ([index, result]) => {
      state.files[index] = result;
      state.completed = index + 1;
      if (result.status === "failed") state.latestFailure = `${result.name}：${result.message}`;
      const next = state.files[index + 1];
      if (next) {
        next.status = "processing";
        next.message = processingMessage;
      }
    };
    try {
      results = await invoke("process_documents", {
        documents: state.files.map(({ path, name }) => ({ path, name })),
        checkOnly,
        alsoUntrack: state.alsoUntrack,
        outputDirectory,
        onResult,
      });
    } finally {
      onResult.onmessage = () => {};
    }
    state.files = results;
    state.completed = results.length;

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
    for (const file of state.files.filter((item) => item.status === "processing")) {
      file.status = "ready";
      file.message = "等待重新处理";
    }
    showNotice(`处理失败：${String(error)}`, "error");
  } finally {
    state.processing = false;
    state.action = null;
    state.latestFailure = null;
  }
}

function clearFiles() {
  state.files = [];
  state.completed = null;
  hideNotice();
}

function removeFile(path) {
  const key = normalizedPath(path);
  state.files = state.files.filter((file) => normalizedPath(file.path) !== key);
  state.completed = null;
  hideNotice();
}

function startDrag() {
  state.dragging = !state.processing;
}

function stopDrag() {
  state.dragging = false;
}

function preventDefault(event) {
  event.preventDefault();
}

const dragHandlers = {
  "tauri://drag-enter": startDrag,
  "tauri://drag-over": startDrag,
  "tauri://drag-leave": stopDrag,
  "tauri://drag-drop": ({ payload }) => {
    stopDrag();
    if (!state.processing) addFiles(payload.paths ?? []);
  },
};
const unlisteners = [];
let mounted = false;

onMounted(() => {
  mounted = true;
  for (const [event, handler] of Object.entries(dragHandlers)) {
    listen(event, handler).then((unlisten) => {
      if (mounted) unlisteners.push(unlisten);
      else unlisten();
    }).catch((error) => console.error(error));
  }
  window.addEventListener("dragover", preventDefault);
  window.addEventListener("drop", preventDefault);
});

onUnmounted(() => {
  mounted = false;
  for (const unlisten of unlisteners) unlisten();
  window.removeEventListener("dragover", preventDefault);
  window.removeEventListener("drop", preventDefault);
});
</script>

<template>
  <ConfigProvider :locale="zhCN" :theme="appTheme">
    <Layout class="app">
      <AppTitlebar
        v-model="preference"
        :mobile="mobile"
        @error="showNotice(`窗口操作失败：${String($event)}`, 'error')"
      />
      <Layout.Content class="workspace">
        <Row :gutter="[16, 16]">
          <Col :xs="24" :md="15" :lg="17">
            <Card class="queue" :class="{ dragging: state.dragging }" size="small" :bordered="false">
              <template #title>
                <Space>
                  <Typography.Text strong>文件队列</Typography.Text>
                  <Badge :count="state.files.length" :show-zero="true" color="#155840" />
                </Space>
              </template>
              <template #extra>
                <Space :size="4">
                  <Button v-if="state.files.length" type="text" :disabled="state.processing" @click="clearFiles">
                    清空
                  </Button>
                  <Button v-if="state.files.length" :disabled="state.processing" @click="selectFiles">
                    <template #icon><PlusOutlined /></template>
                    添加文件
                  </Button>
                </Space>
              </template>

              <Space v-if="state.completed !== null" direction="vertical" class="full-width">
                <Typography.Text role="status">
                  已完成 {{ state.completed }} / {{ state.files.length }}
                </Typography.Text>
                <Progress
                  :percent="Math.floor(100 * state.completed / state.files.length)"
                  :status="state.processing && state.completed < state.files.length ? 'active' : 'normal'"
                  :show-info="false"
                  aria-hidden="true"
                />
                <Alert v-if="state.latestFailure" type="error" show-icon :message="state.latestFailure" />
              </Space>

              <Empty
                v-if="!state.files.length"
                class="queue-empty"
                :image="Empty.PRESENTED_IMAGE_SIMPLE"
              >
                <template #description>
                  <Typography.Text type="secondary">
                    {{ mobile ? "选择 DOC 或 DOCX 文件，可一次添加多个" : "拖放 DOC 或 DOCX 文件到这里，或使用文件选择器" }}
                  </Typography.Text>
                </template>
                <Button type="primary" @click="selectFiles">
                  <template #icon><FolderOpenOutlined /></template>
                  添加文件
                </Button>
              </Empty>

              <List v-else class="file-list" :data-source="state.files" :row-key="file => file.path" aria-label="文件队列">
                <template #renderItem="{ item }">
                  <List.Item :data-status="item.status">
                    <Flex class="full-width" align="start" gap="small">
                      <FileWordOutlined aria-hidden="true" />
                      <div class="file-details">
                        <Typography.Text strong class="file-name">{{ item.name }}</Typography.Text>
                        <Typography.Text type="secondary" class="file-path" :title="item.path">{{ item.path }}</Typography.Text>
                        <Typography.Text v-if="fileMessage(item)" class="file-message">{{ fileMessage(item) }}</Typography.Text>
                      </div>
                      <Tag class="file-status" :color="statusColors[item.status]">{{ statusLabels[item.status] || "待处理" }}</Tag>
                      <Button
                        type="text"
                        size="small"
                        :aria-label="`移除 ${item.name}`"
                        :disabled="state.processing"
                        @click="removeFile(item.path)"
                      >
                        <template #icon><CloseOutlined /></template>
                      </Button>
                    </Flex>
                  </List.Item>
                </template>
              </List>
            </Card>
          </Col>

          <Col :xs="24" :md="9" :lg="7">
            <Card title="处理选项" size="small" :bordered="false">
              <Space direction="vertical" size="middle" class="full-width">
                <Flex justify="space-between" align="center" gap="small">
                  <Space direction="vertical" :size="0">
                    <Typography.Text strong>关闭修订跟踪</Typography.Text>
                    <Typography.Text type="secondary">对生成的副本生效。</Typography.Text>
                  </Space>
                  <Switch v-model:checked="state.alsoUntrack" aria-label="关闭修订跟踪" :disabled="state.processing" />
                </Flex>
                <Alert type="info" show-icon message="每批选择一个输出文件夹，保留原件。" />
                <Button
                  type="primary"
                  block
                  :loading="state.processing && state.action === 'process'"
                  :disabled="!state.files.length || state.processing"
                  @click="processFiles(false)"
                >
                  <template #icon><UnlockOutlined /></template>
                  生成解锁副本
                </Button>
                <Button
                  block
                  :loading="state.processing && state.action === 'check'"
                  :disabled="!state.files.length || state.processing"
                  @click="processFiles(true)"
                >
                  <template #icon><SearchOutlined /></template>
                  仅检测
                </Button>
                <Alert v-if="state.notice" :type="state.notice.type" :message="state.notice.message" show-icon />
              </Space>
            </Card>
          </Col>
        </Row>
      </Layout.Content>
    </Layout>
  </ConfigProvider>
</template>
