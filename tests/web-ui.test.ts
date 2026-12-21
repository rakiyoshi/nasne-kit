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
  const window = guideWindow("2026-12-19");
  expect(window.start).toBe(BigInt(Date.parse("2026-12-18T15:00:00Z") / 1000));
  expect(window.end - window.start).toBe(86400n);
  expect(() => guideWindow("2026-02-30")).toThrow();
  expect(() => guideWindow("")).toThrow();
  expect(window.end).toBe(BigInt(Date.parse("2026-12-19T15:00:00Z") / 1000));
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

test("locale selection uses a saved supported locale, browser language, then English", async () => {
  const { resolveLocale } = await import("../apps/web/src/i18n");
  expect(resolveLocale("en", ["ja-JP"])).toBe("en");
  expect(resolveLocale("ja", ["en-US"])).toBe("ja");
  expect(resolveLocale(null, ["ja-JP", "en"])).toBe("ja");
  expect(resolveLocale("fr", ["JA-jp"])).toBe("ja");
  expect(resolveLocale(null, ["fr-FR", "ja"])).toBe("en");
  expect(resolveLocale(null, [])).toBe("en");
});

test("translations preserve substitutions as text and format dates in JST", async () => {
  const { setLocale, t } = await import("../apps/web/src/i18n");
  const { time } = await import("../apps/web/src/format");
  try {
    setLocale("ja");
    expect(t("Reading {view}…", { view: "<img>{time}" })).toBe("<img>{time}を読み込み中…");
    expect(t("{seconds} seconds", { seconds: 123n })).toBe("123秒");
    expect(time(undefined)).toBe("時刻不明");
    expect(time(0n)).toBe("1970/01/01 9:00 JST");
    setLocale("en");
    expect(t("Refresh")).toBe("Refresh");
    expect(time(0n)).toBe("1 Jan 1970, 09:00 JST");
  } finally { setLocale("en"); }
});

test("static translation keys exist and Japanese messages preserve placeholders", async () => {
  const { japanese } = await import("../apps/web/src/messages");
  const markup = await Bun.file(new URL("../apps/web/index.html", import.meta.url)).text();
  for (const match of markup.matchAll(/data-i18n(?:-aria-label|-placeholder)?="([^"]+)"/g)) {
    const key = match[1]!.replaceAll("&#x27;", "'").replaceAll("&quot;", '"').replaceAll("&amp;", "&");
    expect(Object.hasOwn(japanese, key)).toBe(true);
  }
  for (const [english, translation] of Object.entries(japanese)) {
    expect(translation.match(/\{\w+\}/g)?.sort() ?? []).toEqual(english.match(/\{\w+\}/g)?.sort() ?? []);
  }
});

test("guide aggregation merges matching airings and retains each device's write identity", async () => {
  const { channelKey, mergeGuide } = await import("../apps/web/src/programs");
  const program = {
    $typeName: "nasne.v1.Program" as const, id: "first-id", genres: [],
    broadcastingType: 2, networkId: 1, transportStreamId: 1, serviceId: 1,
    eventId: 7, startTime: 100n, durationSeconds: 60,
  };
  const channel = { ...program, $typeName: "nasne.v1.Channel" as const, name: "Shared name" };
  expect(channelKey({ ...channel, broadcastingType: 0 })).toBe(channelKey({ ...program, broadcastingType: undefined }));
  const otherChannel = { ...channel, serviceId: 2 };
  const other = { ...program, id: "second-id", title: "Other metadata" };
  const result = mergeGuide([
    { deviceId: "first", channels: [channel], programs: [program] },
    { deviceId: "second", channels: [channel, otherChannel], programs: [other, { ...other, serviceId: 2 }] },
  ]);
  expect(result.channels).toHaveLength(2);
  expect(result.programs).toHaveLength(2);
  expect(result.programs[0]!.sources).toEqual([
    { deviceId: "first", program }, { deviceId: "second", program: other },
  ]);
  const recovered = mergeGuide([
    { deviceId: "first", channels: [channel], programs: [{ ...program, title: "[字]" }] },
    { deviceId: "second", channels: [{ ...channel, name: undefined }], programs: [other, other] },
  ]);
  expect(recovered.programs[0]!.title).toBe("Other metadata");
  expect(recovered.programs[0]!.sources).toHaveLength(2);
  expect(recovered.channels[0]!.name).toBe("Shared name");
  for (const change of [{ startTime: 101n }, { durationSeconds: 61 }, { eventId: 8 }, { networkId: 2 }, { broadcastingType: 3 }, { durationSeconds: undefined }]) {
    expect(mergeGuide([
      { deviceId: "first", channels: [], programs: [program] },
      { deviceId: "second", channels: [], programs: [{ ...other, ...change }] },
    ]).programs).toHaveLength(2);
  }
});

test("merged program ordering preserves bigint precision and puts unknown times last", async () => {
  const { sortPrograms } = await import("../apps/web/src/programs");
  const base = { $typeName: "nasne.v1.Program" as const, id: "id", genres: [], deviceId: "device" };
  const unknown = { ...base }, first = { ...base, startTime: 9007199254740992n }, last = { ...base, startTime: 9007199254740993n };
  expect(sortPrograms([unknown, last, first])).toEqual([first, last, unknown]);
  expect(sortPrograms([unknown, first, last], true)).toEqual([last, first, unknown]);
});
