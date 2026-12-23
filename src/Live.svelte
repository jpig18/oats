<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick } from "svelte";
  import { api, clock, type RecorderEvent, type Recording } from "./api";
  import Bars from "./Bars.svelte";
  import NotePage, { type Tab } from "./NotePage.svelte";
  import Transcript from "./Transcript.svelte";

  let { recording = $bindable(), willSend, onstopped }: {
    recording: Recording; willSend: boolean; onstopped: (r: Recording) => void;
  } = $props();

  let tab = $state<Tab>("notes");
  let level = $state(0);
  let now = $state(Date.now());
  let stopping = $state(false);
  let warning = $state("");
  let end = $state<HTMLElement>();
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  const lines = $derived(
    recording.segments.map((s) => ({ key: s.id, me: s.source === "mic", who: s.source === "mic" ? "You" : "Them", at: clock(s.start_ms), text: s.text })),
  );

  function changed() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(save, 600);
  }
  function save() {
    clearTimeout(saveTimer);
    if (!stopping) api.update(recording.id, recording.title, recording.notes).catch((e) => (warning = String(e)));
  }

  async function stop() {
    clearTimeout(saveTimer);
    stopping = true;
    try {
      onstopped(await api.stop(recording.title, recording.notes));
    } catch (e) {
      warning = String(e);
      stopping = false;
    }
  }

  function merge(segment: Recording["segments"][number], removed: number[]) {
    const rest = recording.segments.filter((s) => s.id !== segment.id && !removed.includes(s.id));
    recording.segments = [...rest, segment].sort((a, b) => a.start_ms - b.start_ms);
  }

  $effect(() => {
    // Follow new lines unless the reader has scrolled up.
    lines.length;
    const box = end?.closest(".scroll");
    if (tab === "transcript" && box && box.scrollHeight - box.scrollTop - box.clientHeight < 260) tick().then(() => end?.scrollIntoView({ block: "center" }));
  });

  onMount(() => {
    const events = listen<RecorderEvent>("recorder", ({ payload }) => {
      if (payload.kind === "warning") warning = payload.message;
      else merge(payload.segment, payload.removed);
    });
    // Catch up on lines that arrived while another page was open.
    api.status().then((s) => {
      if (s.active?.id === recording.id) for (const seg of s.active.segments) merge(seg, []);
    });
    const timer = setInterval(async () => {
      now = Date.now();
      level = Math.max(...((await api.levels()) ?? [0]));
    }, 140);
    return () => {
      clearInterval(timer);
      if (!stopping) save();
      events.then((off) => off());
    };
  });
</script>

{#snippet chips()}<span class="pill time">{clock(now - new Date(recording.started_at).getTime())}</span>{/snippet}
{#snippet tools()}
  <span class="pill recorder">
    <Bars {level} />
    <button aria-label={willSend ? "Stop and send to Granola" : "Stop transcribing"} title={willSend ? "Stop and send to Granola" : "Stop transcribing"} disabled={stopping} onclick={stop}><i></i></button>
  </span>
{/snippet}

<NotePage bind:title={recording.title} editable={!stopping} bind:tab tabs={["notes", "transcript"]} onedit={changed} {chips} {tools}>
  {#if stopping}<p class="card"><i class="spin"></i>Finishing transcript</p>{/if}
  {#if warning}<p class="error" role="alert">{warning}</p>{/if}
  {#if tab === "notes"}
    <!-- svelte-ignore a11y_autofocus -->
    <textarea autofocus aria-label="My notes" placeholder="Write notes…" bind:value={recording.notes} oninput={changed} disabled={stopping}></textarea>
    <p class="hint">Transcribing on this computer. Let people know. {willSend ? "Stopping sends the transcript to Granola, which writes your notes." : ""}</p>
  {:else}
    <Transcript {lines} />
    <div class="wait" bind:this={end} aria-label="Listening"><i></i><i></i><i></i></div>
  {/if}
</NotePage>

<style>
  .time { height: 32px; border-radius: 16px; font-variant-numeric: tabular-nums; color: var(--ink-2); }
  .recorder { height: 32px; border-radius: 16px; padding: 0 8px 0 11px; gap: 9px; }
  .recorder:hover { background: var(--raised) !important; }
  .recorder button { width: 22px; height: 22px; display: grid; place-items: center; border-radius: 6px; }
  .recorder button:hover { background: var(--soft-2); }
  .recorder i { width: 11px; height: 11px; border-radius: 2.5px; background: var(--ink-3); }
  textarea { flex: 1; min-height: 240px; border: 0; background: none; resize: none; padding: 0; font-size: 15px; line-height: 24px; user-select: text; cursor: text; }
  .hint { font-size: 12.5px; color: var(--ink-3); }
  .card { display: flex; align-items: center; gap: 12px; background: var(--raised); border-radius: 10px; padding: 11px 14px; margin: 0 -14px 20px; box-shadow: 0 2px 10px #00000014; color: var(--accent); font-weight: 500; font-size: 13px; }
  .spin { width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--accent); border-right-color: transparent; animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
  .wait { display: flex; gap: 5px; padding: 18px 4px; }
  .wait i { width: 5px; height: 5px; border-radius: 50%; background: var(--ink-4); animation: blink 1.4s infinite both; }
  .wait i:nth-child(2) { animation-delay: .2s; }
  .wait i:nth-child(3) { animation-delay: .4s; }
  @keyframes blink { 0%, 80%, 100% { opacity: .35; } 40% { opacity: 1; } }
</style>
