// Radix Themes chooses its colours by class, so keep it in step with the system.
const dark = matchMedia("(prefers-color-scheme: dark)");
const apply = () => (document.documentElement.className = dark.matches ? "dark" : "light");
dark.addEventListener("change", apply);
apply();
