import { invoke } from "@tauri-apps/api/core";
import DOMPurify from "dompurify";
import { marked } from "marked";

export type Settings = { model: string; language: string };
export type Model = { id: string; label: string; megabytes: number; installed: boolean };
export type Segment = { id: number; source: "mic" | "system"; start_ms: number; end_ms: number; text: string };
export type Recording = {
  id: string;
  title: string;
  started_at: string;
  notes: string;
  segments: Segment[];
  upload: { meeting_id: string | null; url: string | null };
  error: string | null;
};
export type Meeting = {
  id: string;
  title: string;
  meeting_at: string;
  ends_at: string | null;
  participants: string[];
  participants_omitted: number;
  captured_by_me: boolean;
  in_workspace: boolean;
};
export type Scope = { kind: "home" | "mine" | "team" } | { kind: "folder"; id: string };
export type Folder = { id: string; title: string; parent: string | null; shared: boolean };
export type MeetingList = { upcoming: Meeting[]; past: Meeting[]; next_cursor: string | null };
export type MeetingDetail = Meeting & { url: string | null; summary: string; private_notes: string };
export type Account = { email: string; workspace: string; can_create: boolean; can_read_transcripts: boolean };
export type Status = { signed_in: boolean; settings: Settings; models: Model[]; active: Recording | null };
export type RecorderEvent =
  | { kind: "segment"; segment: Segment; removed: number[] }
  | { kind: "warning"; message: string };

export const api = {
  status: () => invoke<Status>("status"),
  signIn: () => invoke<void>("sign_in"),
  cancelSignIn: () => invoke<void>("cancel_sign_in"),
  signOut: () => invoke<void>("sign_out"),
  account: () => invoke<Account>("account"),
  meetings: (scope: Scope, query?: string, cursor?: string) => invoke<MeetingList>("meetings", { scope, query, cursor }),
  folders: () => invoke<Folder[]>("folders"),
  ask: (question: string) => invoke<string>("ask", { question }),
  meeting: (id: string) => invoke<MeetingDetail>("meeting", { id }),
  transcript: (id: string, offset = 0) =>
    invoke<{ text: string; next_offset: number | null; unavailable: string | null }>("transcript", { id, offset }),
  openNote: (url: string) => invoke<void>("open_note", { url }),
  start: (title: string) => invoke<Recording>("start_recording", { title }),
  levels: () => invoke<[number, number] | null>("levels"),
  stop: (title: string, notes: string) => invoke<Recording>("stop_recording", { title, notes }),
  update: (id: string, title: string, notes: string) => invoke<void>("update_recording", { id, title, notes }),
  pending: () => invoke<Recording[]>("pending_recordings"),
  remove: (id: string) => invoke<void>("delete_recording", { id }),
  upload: (id: string) => invoke<Recording>("upload_recording", { id }),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  download: (id: string) => invoke<void>("download_model", { id }),
};

/** Notes can hold text from other people, so the HTML is sanitized and links are inert. */
export function markdown(text: string): string {
  return DOMPurify.sanitize(marked.parse(text, { async: false, gfm: true, breaks: true }), {
    FORBID_TAGS: ["img", "style", "form", "input", "iframe", "svg", "video", "audio"],
    FORBID_ATTR: ["style", "href", "id", "class"],
  });
}

export const time = (iso: string) =>
  new Date(iso).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

export function day(iso: string): string {
  const date = new Date(iso);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diff = Math.round((start(date) - start(new Date())) / 86_400_000);
  if (diff === 0) return "Today";
  if (diff === -1) return "Yesterday";
  if (diff === 1) return "Tomorrow";
  const year = date.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
  return date.toLocaleDateString(undefined, { weekday: "short", month: "long", day: "numeric", year });
}

/** "Hopper,Grace M. (grace@example.org)" becomes "Grace M. Hopper". */
export function person(raw: string): string {
  const name = raw.replace(/\s*\([^()]*@[^()]*\)\s*$/, "").replace(/ from .*$/, "").trim();
  const parts = name.split(",").map((p) => p.trim());
  return (parts.length === 2 ? `${parts[1]} ${parts[0]}` : name) || raw.replace(/[()]/g, "").trim();
}

export const clock = (ms: number) => {
  const s = Math.floor(ms / 1000);
  const mm = String(Math.floor(s / 60) % 60).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${mm}:${ss}` : `${mm}:${ss}`;
};

/** "Dan, Kai & 2 others", as under a note's title. */
export function people(m: Meeting): string {
  const names = m.participants.map(person);
  const first = names.map((n) => (names.length > 1 ? n.split(" ")[0] : n));
  const others = m.participants_omitted + Math.max(0, first.length - 2);
  if (first.length < 2) return first[0] ?? (m.captured_by_me ? "Me" : "");
  return others ? `${first[0]}, ${first[1]} & ${others} ${others === 1 ? "other" : "others"}` : `${first[0]} & ${first[1]}`;
}
