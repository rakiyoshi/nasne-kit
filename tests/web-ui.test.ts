import { expect, test } from "bun:test";
import { today, guideWindow, guidePosition, capacityPercent } from "../apps/web/src/format";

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
  expect(guidePosition(90n, 20, 100n, 200n)).toEqual({ left: 0, width: 10, start: 100n, end: 110n });
  expect(guidePosition(190n, 20, 100n, 200n)).toEqual({ left: 90, width: 10, start: 190n, end: 200n });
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
