const dateTime = new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", dateStyle: "medium", timeStyle: "short" });
const clock = new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

export function time(seconds: bigint | undefined) {
  return seconds === undefined ? "Unknown time" : `${dateTime.format(new Date(Number(seconds) * 1000))} JST`;
}

export function shortTime(seconds: bigint | undefined) {
  return seconds === undefined ? "Unknown" : clock.format(new Date(Number(seconds) * 1000));
}

export function today(now = new Date()) {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Tokyo", year: "numeric", month: "2-digit", day: "2-digit" }).format(now);
}

export function guideWindow(day: string, hour: number) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !Number.isInteger(hour) || hour < 0 || hour > 20) throw new Error("Invalid guide date or hour");
  const value = new Date(`${day}T${String(hour).padStart(2, "0")}:00:00+09:00`);
  if (!Number.isFinite(value.getTime()) || today(value) !== day) throw new Error("Invalid guide date");
  const start = BigInt(value.getTime() / 1000);
  return { start, end: start + 14400n };
}

export function guidePosition(start: bigint | undefined, duration: number | undefined, from: bigint, to: bigint) {
  if (start === undefined || duration === undefined || duration === 0) return undefined;
  const end = start + BigInt(duration);
  if (end <= from || start >= to) return undefined;
  const clippedStart = start < from ? from : start;
  const clippedEnd = end > to ? to : end;
  return { left: Number(clippedStart - from) / Number(to - from) * 100, width: Number(clippedEnd - clippedStart) / Number(to - from) * 100, start: clippedStart, end: clippedEnd };
}

export function capacityPercent(used: bigint | undefined, total: bigint | undefined) {
  return used === undefined || total === undefined || total === 0n ? undefined : Number(used * 100n / total);
}
