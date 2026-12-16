import { createConnectivityClient } from "@nasne-kit/api-client";

const client = createConnectivityClient(window.location.origin);
const form = document.querySelector("form")!;
const input = document.querySelector("input")!;
const button = document.querySelector("button")!;
const status = document.querySelector<HTMLElement>('[role="status"]')!;

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  button.disabled = true;
  status.textContent = "Sending...";
  try {
    const response = await client.echo({ text: input.value });
    status.textContent = `Echo: ${response.text}`;
  } catch (error) {
    status.textContent = error instanceof Error ? error.message : "RPC failed";
  } finally {
    button.disabled = false;
  }
});
