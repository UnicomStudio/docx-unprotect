import { computed, onMounted, onUnmounted, ref, watch, watchEffect } from "vue";

const themeKey = "docx-unprotect-theme";

function savedTheme() {
  try {
    const saved = localStorage.getItem(themeKey);
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    // The theme still works when storage is unavailable.
  }
  return "system";
}

export function useTheme() {
  const preference = ref(savedTheme());
  const systemTheme = matchMedia("(prefers-color-scheme: dark)");

  const systemDark = ref(systemTheme.matches);
  const dark = computed(() => preference.value === "system" ? systemDark.value : preference.value === "dark");
  const syncSystemTheme = (event) => { systemDark.value = event.matches; };

  watchEffect(() => {
    document.documentElement.dataset.theme = dark.value ? "dark" : "light";
  });
  watch(preference, (value) => {
    try {
      localStorage.setItem(themeKey, value);
    } catch {
      // Keep the current window's choice.
    }
  });
  onMounted(() => systemTheme.addEventListener("change", syncSystemTheme));
  onUnmounted(() => systemTheme.removeEventListener("change", syncSystemTheme));
  return { preference, dark };
}
