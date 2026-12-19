import { expect, test } from "@playwright/test";
import { readFileSync, readdirSync } from "node:fs";
import config from "../../apps/web/vite.config";

test("Web configuration requires environment variables and rejects unsafe origins without printing values", () => {
  const originalOrigin = process.env.NASNE_API_ORIGIN;
  const originalToken = process.env.NASNE_API_TOKEN;
  const serve = () => config({ command: "serve", mode: "development", isPreview: false });
  try {
    process.env.NASNE_API_TOKEN = "synthetic-test-token-00000000000000";
    for (const origin of ["", "file:///private", "http://user:private@localhost", "http://localhost/path", "http://localhost?private", "http://localhost#private"]) {
      process.env.NASNE_API_ORIGIN = origin;
      expect(serve).toThrow(/^NASNE_API_ORIGIN must be/);
    }
    process.env.NASNE_API_ORIGIN = "http://127.0.0.1:8080";
    for (const token of ["", "x".repeat(31), "x".repeat(129), "private\ncredential".repeat(3)]) {
      process.env.NASNE_API_TOKEN = token;
      expect(serve).toThrow(/^NASNE_API_TOKEN must contain/);
    }
    for (const length of [32, 128]) {
      process.env.NASNE_API_TOKEN = "x".repeat(length);
      const result = serve();
      expect(result.envDir).toBe(false);
      expect(result.server?.host).toBe("127.0.0.1");
      expect(result.preview?.host).toBe("127.0.0.1");
      expect(result.server?.proxy?.["/nasne.v1."]).toMatchObject({ target: "http://127.0.0.1:8080", followRedirects: false });
    }
    delete process.env.NASNE_API_ORIGIN;
    delete process.env.NASNE_API_TOKEN;
    expect(serve).toThrow(/^NASNE_API_ORIGIN must be/);
    expect(config({ command: "build", mode: "production", isPreview: false })).toEqual({ envDir: false });
  } finally {
    if (originalOrigin === undefined) delete process.env.NASNE_API_ORIGIN;
    else process.env.NASNE_API_ORIGIN = originalOrigin;
    if (originalToken === undefined) delete process.env.NASNE_API_TOKEN;
    else process.env.NASNE_API_TOKEN = originalToken;
  }
});

test("built assets contain neither the synthetic token nor the API origin", () => {
  const directory = new URL("../../apps/web/dist/assets/", import.meta.url);
  for (const name of readdirSync(directory)) {
    const contents = readFileSync(new URL(name, directory), "utf8");
    expect(contents).not.toContain("synthetic-test-token-00000000000000");
    expect(contents).not.toContain("synthetic-write-token-0000000000000000");
    expect(contents).not.toContain("http://127.0.0.1:8080");
    expect(contents).not.toContain("http://127.0.0.1:28080");
  }
});
