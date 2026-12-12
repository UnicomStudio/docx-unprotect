const themeKey = "docx-unprotect-theme";
const systemTheme = matchMedia("(prefers-color-scheme: dark)");
let themePreference = "system";

try {
  const saved = localStorage.getItem(themeKey);
  if (saved === "light" || saved === "dark") themePreference = saved;
} catch {
  // The theme still works when storage is unavailable.
}

function applyTheme() {
  document.documentElement.dataset.theme = themePreference === "system"
    ? (systemTheme.matches ? "dark" : "light")
    : themePreference;
}

applyTheme();
systemTheme.addEventListener("change", applyTheme);
document.addEventListener("DOMContentLoaded", () => {
  const control = document.querySelector("#theme");
  control.value = themePreference;
  control.addEventListener("change", () => {
    themePreference = control.value;
    applyTheme();
    try {
      localStorage.setItem(themeKey, themePreference);
    } catch {
      // Keep the current window's choice.
    }
  });
});
