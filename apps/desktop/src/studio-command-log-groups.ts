import type {StudioStoredCommandLog} from "@codex-manager/shared-types";

export interface StudioCommandLogDay {
  key: string;
  date: Date;
  logs: StudioStoredCommandLog[];
}

export function groupCommandLogsByLocalDay(logs: readonly StudioStoredCommandLog[]): StudioCommandLogDay[] {
  const groups = new Map<string, StudioCommandLogDay>();
  const ordered = [...logs].sort((left, right) => right.capturedAt - left.capturedAt);

  for (const log of ordered) {
    const date = new Date(log.capturedAt * 1000);
    const key = [date.getFullYear(), String(date.getMonth() + 1).padStart(2, "0"), String(date.getDate()).padStart(2, "0")].join("-");
    let group = groups.get(key);
    if (!group) {
      group = {key, date, logs: []};
      groups.set(key, group);
    }
    group.logs.push(log);
  }

  return [...groups.values()];
}
