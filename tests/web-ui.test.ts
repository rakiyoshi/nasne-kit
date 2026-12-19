import { expect, test } from "bun:test";
import { today, guideWindow, guidePosition, guideNowPosition, capacityPercent, capacity, programText } from "../apps/web/src/format";

test("storage capacities use decimal GB rounded to two places", () => {
  expect(capacity(998_373_937_152n)).toBe("998.37 GB");
  expect(capacity(0n)).toBe("0.00 GB");
  expect(capacity(undefined)).toBe("Unknown");
  expect(capacity(994_999_999n)).toBe("0.99 GB");
  expect(capacity(995_000_000n)).toBe("1.00 GB");
  expect(capacity(18_446_744_073_709_551_615n)).toBe("18,446,744,073.71 GB");
});

test("guide dates use JST, cross UTC midnight, and reject normalized invalid dates", () => {
  expect(today(new Date("2026-12-18T15:00:00Z"))).toBe("2026-12-19");
  const window = guideWindow("2026-12-19", 0);
  expect(window.start).toBe(BigInt(Date.parse("2026-12-18T15:00:00Z") / 1000));
  expect(window.end - window.start).toBe(14400n);
  expect(() => guideWindow("2026-02-30", 0)).toThrow();
  expect(() => guideWindow("", 0)).toThrow();
  expect(() => guideWindow("2026-12-19", 21)).toThrow();
});

test("guide tiles clip overnight programs and preserve gaps and unknown duration", () => {
  expect(guidePosition(90n, 20, 100n, 200n)).toEqual({ top: 0, height: 10, start: 100n, end: 110n });
  expect(guidePosition(190n, 20, 100n, 200n)).toEqual({ top: 90, height: 10, start: 190n, end: 200n });
  expect(guidePosition(200n, 20, 100n, 200n)).toBeUndefined();
  expect(guidePosition(90n, 10, 100n, 200n)).toBeUndefined();
  expect(guidePosition(120n, undefined, 100n, 200n)).toBeUndefined();
  expect(guidePosition(undefined, 10, 100n, 200n)).toBeUndefined();
});

test("capacity percentage does not lose uint64 precision or treat missing values as zero", () => {
  expect(capacityPercent(18446744073709551614n, 18446744073709551615n)).toBe(99);
  expect(capacityPercent(0n, 100n)).toBe(0);
  expect(capacityPercent(undefined, 100n)).toBeUndefined();
  expect(capacityPercent(0n, 0n)).toBeUndefined();
});

test("program marks use readable labels for legacy and Unicode forms without changing other text", () => {
  expect(programText("Synthetic\ue0fe🈑🈑️[字]")).toBe("Synthetic");
  expect(programText("\ue193Synthetic\ue192\ue195\ue184\ue182")).toBe("[新]Synthetic[再][終][解][二]");
  expect(programText("🈟Synthetic🈑🈞🈡🈖🈔")).toBe("[新]Synthetic[再][終][解][二]");
  const literal = "日本語 字幕 ★ English ★ 😀 <img src=x>\ue000\u{f0000}";
  expect(programText(literal)).toBe(literal);
  expect(programText("")).toBe("");
});

test("current-time marker follows the displayed window and hides outside it", () => {
  expect(guideNowPosition(99n, 100n, 200n)).toBeUndefined();
  expect(guideNowPosition(100n, 100n, 200n)).toBe(0);
  expect(guideNowPosition(125n, 100n, 200n)).toBe(25);
  expect(guideNowPosition(199n, 100n, 200n)).toBe(99);
  expect(guideNowPosition(200n, 100n, 200n)).toBeUndefined();
});
