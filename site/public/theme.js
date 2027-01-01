// Radix Themes chooses its colours by class, so keep it in step with the system.
// "js" says that the menu button works.
const dark = matchMedia("(prefers-color-scheme: dark)");
const apply = () => (document.documentElement.className = `js ${dark.matches ? "dark" : "light"}`);
dark.addEventListener("change", apply);
apply();
