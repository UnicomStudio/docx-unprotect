<script setup>
import { computed } from "vue";
import { BorderOutlined, BulbFilled, BulbOutlined, CloseOutlined, DesktopOutlined, MinusOutlined } from "@ant-design/icons-vue";
import Button from "ant-design-vue/es/button";
import Flex from "ant-design-vue/es/flex";
import Space from "ant-design-vue/es/space";
import Tooltip from "ant-design-vue/es/tooltip";
import Typography from "ant-design-vue/es/typography";

const props = defineProps({
  mobile: Boolean,
});
const preference = defineModel({ type: String, required: true });
const emit = defineEmits(["error"]);
const appWindow = props.mobile ? null : window.__TAURI__.window?.getCurrentWindow();
const themes = {
  system: { label: "跟随系统", icon: DesktopOutlined, next: "light" },
  light: { label: "浅色", icon: BulbFilled, next: "dark" },
  dark: { label: "深色", icon: BulbOutlined, next: "system" },
};
const currentTheme = computed(() => themes[preference.value]);
const themeHint = computed(() =>
  `外观：${currentTheme.value.label}，切换为${themes[currentTheme.value.next].label}`,
);

async function runWindowAction(action) {
  try {
    await appWindow[action]();
  } catch (error) {
    emit("error", error);
  }
}
</script>

<template>
  <Flex component="header" align="center" gap="small" class="titlebar">
    <div class="titlebar-drag" :data-tauri-drag-region="appWindow ? 'deep' : undefined">
      <img src="./assets/app-icon.svg" alt="" draggable="false" width="28" height="28" />
      <Typography.Text strong>DOCX 解锁工具</Typography.Text>
    </div>
    <Tooltip :title="themeHint" placement="bottom">
      <Button type="text" :aria-label="themeHint" @click="preference = currentTheme.next">
        <template #icon><component :is="currentTheme.icon" /></template>
      </Button>
    </Tooltip>
    <Space v-if="appWindow" :size="0">
      <Button type="text" aria-label="最小化" title="最小化" @click="runWindowAction('minimize')">
        <template #icon><MinusOutlined /></template>
      </Button>
      <Button type="text" aria-label="最大化或还原" title="最大化或还原" @click="runWindowAction('toggleMaximize')">
        <template #icon><BorderOutlined /></template>
      </Button>
      <Button type="text" danger aria-label="关闭" title="关闭" @click="runWindowAction('close')">
        <template #icon><CloseOutlined /></template>
      </Button>
    </Space>
  </Flex>
</template>
