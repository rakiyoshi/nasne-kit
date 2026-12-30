import { t, locale } from "./i18n";
const dateTime = {
  en: new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", dateStyle: "medium", timeStyle: "short" }),
  ja: new Intl.DateTimeFormat("ja-JP", { timeZone: "Asia/Tokyo", dateStyle: "medium", timeStyle: "short" }),
};
const weekdays = {
  en: new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", weekday: "long" }),
  ja: new Intl.DateTimeFormat("ja-JP", { timeZone: "Asia/Tokyo", weekday: "long" }),
};
const clock = new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

// ARIB program marks: legacy PUA from device JSON and Unicode from binary EPG.
// Mapping evidence: https://www.unicode.org/L2/L2007/07259-japanese-tv.pdf (pages 4–5).
const broadcastMarks = [
  ["\ue0f8", "🅊", "HV"], ["\ue0f9", "🅌", "SD"], ["\ue0fa", "🄿", "P"],
  ["\ue0fb", "🅆", "W"], ["\ue0fc", "🅋", "MV"], ["\ue0fd", "🈐", "手"],
  ["\ue0ff", "🈒", "双"], ["\ue180", "🈓", "デ"],
  ["\ue181", "🅂", "S"], ["\ue182", "🈔", "二"], ["\ue183", "🈕", "多"],
  ["\ue184", "🈖", "解"], ["\ue185", "🅍", "SS"], ["\ue186", "🄱", "B"],
  ["\ue187", "🄽", "N"], ["\ue18a", "🈗", "天"], ["\ue18b", "🈘", "交"],
  ["\ue18c", "🈙", "映"], ["\ue18d", "🈚", "無"], ["\ue18e", "🈛", "料"],
  ["\ue190", "🈜", "前"], ["\ue191", "🈝", "後"], ["\ue192", "🈞", "再"],
  ["\ue193", "🈟", "新"], ["\ue194", "🈠", "初"], ["\ue195", "🈡", "終"],
  ["\ue196", "🈢", "生"], ["\ue197", "🈣", "販"], ["\ue198", "🈤", "声"],
  ["\ue199", "🈥", "吹"], ["\ue19a", "🅎", "PPV"], ["\ue19b", "㊙", "秘"],
  ["\ue19c", "🈀", "ほか"],
];
const broadcastLabels = new Map(broadcastMarks.flatMap(([legacy, unicode, label]) =>
  [[legacy, `[${label}]`], [unicode, `[${label}]`]] as [string, string][]));

export function programText(value: string) {
  // Caption availability is hidden in Web; the API retains the original text.
  const visible = value.replace(/\ue0fe|\u{1f211}[\ufe0e\ufe0f]?|\[字\]/gu, "");
  return visible.replace(/[\uE000-\uF8FF\u{1F100}-\u{1F2FF}㊙]/gu, mark => broadcastLabels.get(mark) ?? mark);
}

export function time(seconds: bigint | undefined) {
  return seconds === undefined ? t("Unknown time") : `${dateTime[locale].format(new Date(Number(seconds) * 1000))} JST`;
}

export function shortTime(seconds: bigint | undefined) {
  return seconds === undefined ? t("Unknown") : clock.format(new Date(Number(seconds) * 1000));
}

export function weekday(seconds: bigint) {
  return weekdays[locale].format(new Date(Number(seconds) * 1000));
}

export function today(now = new Date()) {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Tokyo", year: "numeric", month: "2-digit", day: "2-digit" }).format(now);
}

export function guideWindow(day: string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) throw new Error("Invalid guide date");
  const value = new Date(`${day}T00:00:00+09:00`);
  if (!Number.isFinite(value.getTime()) || today(value) !== day) throw new Error("Invalid guide date");
  const start = BigInt(value.getTime() / 1000);
  return { start, end: start + 86400n };
}

export function guidePosition(start: bigint | undefined, duration: number | undefined, from: bigint, to: bigint) {
  if (start === undefined || duration === undefined || duration === 0) return undefined;
  const end = start + BigInt(duration);
  if (end <= from || start >= to) return undefined;
  const clippedStart = start < from ? from : start;
  const clippedEnd = end > to ? to : end;
  return { top: Number(clippedStart - from) / Number(to - from) * 100, height: Number(clippedEnd - clippedStart) / Number(to - from) * 100, start: clippedStart, end: clippedEnd };
}

export function guideNowPosition(now: bigint, from: bigint, to: bigint) {
  return now < from || now >= to ? undefined : Number(now - from) / Number(to - from) * 100;
}

export function capacityPercent(used: bigint | undefined, total: bigint | undefined) {
  return used === undefined || total === undefined || total === 0n ? undefined : Number(used * 100n / total);
}

export function capacity(input: bigint | undefined) {
  if (input === undefined) return t("Unknown");
  const hundredths = (input + 5_000_000n) / 10_000_000n;
  return `${(hundredths / 100n).toLocaleString(locale)}.${(hundredths % 100n).toString().padStart(2, "0")} GB`;
}
