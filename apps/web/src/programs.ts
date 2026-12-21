import type { Channel, Program } from "@nasne-kit/api-client";
import { programText } from "./format";

export type ProgramSource = { deviceId: string; program: Program };
export type LocatedProgram = Program & { deviceId: string; sources?: ProgramSource[] };

export const channelKey = (channel: Channel | Program) =>
  JSON.stringify([channel.broadcastingType ?? 0, channel.networkId, channel.transportStreamId, channel.serviceId]);

export function mergeGuide(results: { deviceId: string; programs: Program[]; channels: Channel[] }[]) {
  const programs = new Map<string, LocatedProgram>();
  const channels = new Map<string, Channel>();
  for (const result of results) {
    for (const channel of result.channels) {
      const key = channelKey(channel);
      if (!programText(channels.get(key)?.name ?? "").trim()) channels.set(key, channel);
    }
    for (const program of result.programs) {
      const identity = [program.broadcastingType, program.networkId, program.transportStreamId, program.serviceId, program.eventId, program.startTime?.toString(), program.durationSeconds];
      const key = identity.every(value => value !== undefined)
        ? JSON.stringify(identity) : JSON.stringify([result.deviceId, program.id]);
      const source = { deviceId: result.deviceId, program };
      const existing = programs.get(key);
      if (existing) {
        if (!existing.sources!.some(source => source.deviceId === result.deviceId)) existing.sources!.push(source);
        if (!programText(existing.title ?? "").trim()) existing.title = program.title;
        if (!existing.description?.trim()) existing.description = program.description;
      }
      else programs.set(key, { ...program, deviceId: result.deviceId, sources: [source] });
    }
  }
  return { programs: sortPrograms([...programs.values()]), channels: [...channels.values()] };
}

export function sortPrograms(programs: LocatedProgram[], descending = false) {
  return programs.sort((a, b) => {
    if (a.startTime === undefined) return b.startTime === undefined ? 0 : 1;
    if (b.startTime === undefined) return -1;
    const order = a.startTime < b.startTime ? -1 : a.startTime > b.startTime ? 1 : 0;
    return descending ? -order : order;
  });
}
