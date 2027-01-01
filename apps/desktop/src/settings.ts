/** Remembered between windows and sessions. Plainview works the same without them. */
const defaults = { fontSize: 13, wrap: false, sidebar: 260 };
type Values = typeof defaults;

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

function read(): Values {
  try {
    return { ...defaults, ...JSON.parse(localStorage.getItem("settings") ?? "{}") };
  } catch {
    return { ...defaults };
  }
}

class Settings {
  private values = read();
  onChange: () => void = () => {};

  constructor() {
    this.apply();
    window.addEventListener("storage", () => {
      this.values = read();
      this.apply();
      this.onChange();
    });
  }

  private set(change: Partial<Values>) {
    Object.assign(this.values, change);
    try {
      localStorage.setItem("settings", JSON.stringify(this.values));
    } catch {
      // They still apply to this window.
    }
    this.apply();
    this.onChange();
  }

  private apply() {
    const { style } = document.documentElement;
    style.setProperty("--code-size", `${this.values.fontSize}px`);
    style.setProperty("--sidebar", `${this.values.sidebar}px`);
  }

  get fontSize() { return this.values.fontSize; }
  set fontSize(size: number) { this.set({ fontSize: clamp(size, 9, 32) }); }
  get wrap() { return this.values.wrap; }
  set wrap(wrap: boolean) { this.set({ wrap }); }
  set sidebar(width: number) { this.set({ sidebar: clamp(Math.round(width), 140, 600) }); }
}

export const settings = new Settings();
