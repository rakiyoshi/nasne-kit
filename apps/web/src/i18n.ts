import { japanese } from "./messages";

export type Locale = "en" | "ja";
export type Message = keyof typeof japanese;

export function resolveLocale(saved: string | null, languages: readonly string[]): Locale {
  if (saved === "en" || saved === "ja") return saved;
  return languages[0]?.toLowerCase().split("-")[0] === "ja" ? "ja" : "en";
}

function initialLocale(): Locale {
  let saved: string | null = null;
  try { saved = localStorage.getItem("nasne-kit.locale"); } catch { /* Storage may be disabled. */ }
  return resolveLocale(saved, typeof navigator === "undefined" ? [] : navigator.languages ?? []);
}

export let locale = initialLocale();

export function setLocale(next: Locale) {
  locale = next;
  try { localStorage.setItem("nasne-kit.locale", next); } catch { /* Keep the selection for this session. */ }
}

export function t(message: Message, values: Record<string, string | number | bigint> = {}): string {
  const template = locale === "ja" ? japanese[message] : message;
  return template.replace(/\{(\w+)\}/g, (placeholder, key: string) =>
    Object.hasOwn(values, key) ? String(values[key]) : placeholder);
}

export function translatePage() {
  document.documentElement.lang = locale;
  for (const node of document.querySelectorAll<HTMLElement>("[data-i18n]")) {
    node.textContent = t(node.dataset.i18n as Message);
  }
  for (const attribute of ["aria-label", "placeholder"]) {
    for (const node of document.querySelectorAll<HTMLElement>(`[data-i18n-${attribute}]`)) {
      node.setAttribute(attribute, t(node.getAttribute(`data-i18n-${attribute}`) as Message));
    }
  }
}
