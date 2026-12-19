import { t } from "./i18n";
import { Code, ConnectError } from "@nasne-kit/api-client";

export function element<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
}

export function fields(entries: [string, string][]) {
  const list = element("dl");
  for (const [label, value] of entries) {
    const row = element("div");
    row.append(element("dt", label), element("dd", value));
    list.append(row);
  }
  return list;
}

export function showError(container: HTMLElement, error: unknown) {
  const message = error instanceof ConnectError
    ? error.code === Code.Unauthenticated
      ? t("Authentication failed. Check NASNE_API_TOKEN on the API and Web servers.")
      : t("Read failed ({code}). Check the API and device, then refresh.", { code: Code[error.code] })
    : t("Unable to read data. Check the local servers, then refresh.");
  const text = element("p", message);
  text.className = "error";
  text.setAttribute("role", "alert");
  container.append(text);
}

export function empty(container: HTMLElement, message: string) {
  const text = element("p", message);
  text.className = "empty";
  container.append(text);
}
