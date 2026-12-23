<script lang="ts">
  import Calendar from "@lucide/svelte/icons/calendar";
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";
  import UsersRound from "@lucide/svelte/icons/users-round";
  import { onMount } from "svelte";
  import { api, day, markdown, person, time, type MeetingDetail } from "./api";
  import AskBar from "./AskBar.svelte";
  import NotePage, { type Tab } from "./NotePage.svelte";
  import Transcript, { type Line } from "./Transcript.svelte";

  let { id, canRead, url = $bindable() }: { id: string; canRead: boolean; url: string | null } = $props();

  let detail = $state<MeetingDetail | null>(null);
  let error = $state("");
  let tab = $state<Tab>("enhanced");
  let lines = $state<Line[]>([]);
  let next = $state<number | null>(0);
  let missing = $state("");
  let busy = $state(false);
  let copied = $state(false);
  let showPeople = $state(false);
  let writing = $state(false);
  let gone = false;

  const reasons: Record<string, string> = {
    transcript_pending: "The transcript isn't ready yet. Try again in a few minutes.",
    not_happened_yet: "This meeting hasn't happened yet.",
    transcript_deleted: "The transcript was deleted.",
  };

  async function load() {
    error = "";
    try {
      detail = await api.meeting(id);
      url = detail.url;
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    // A new note's summary is written in the background; look again until it's there.
    (async () => {
      await load();
      const recent = detail && Date.now() - +new Date(detail.meeting_at) < 86_400_000;
      writing = !!recent && !detail!.summary;
      for (let i = 0; i < 9 && !gone && writing; i++) {
        await new Promise((r) => setTimeout(r, 15_000));
        if (!gone) await load();
        if (detail?.summary) writing = false;
      }
      writing = false;
    })();
    return () => {
      gone = true;
      url = null;
    };
  });

  async function more() {
    if (next === null || busy) return;
    busy = true;
    error = "";
    try {
      const page = await api.transcript(id, next);
      for (const block of page.text.split(/\n\n+/).filter((b) => b.trim())) {
        const m = block.match(/^(?:\[([^\]]+)\]\s*)?([^:\n]{1,80}):\s*([\s\S]*)$/);
        const who = m?.[2] ?? "";
        const me = who === "Microphone" || who === "Me";
        lines.push({ key: lines.length, me, who: me ? (detail?.captured_by_me ? "You" : "Me") : who === "System audio" ? "Them" : who, at: m?.[1] ?? "", text: m?.[3] ?? block });
      }
      next = page.next_offset;
      if (!lines.length) missing = reasons[page.unavailable ?? ""] ?? "This meeting has no transcript.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  $effect(() => {
    if (tab === "transcript" && canRead && next === 0 && !busy && !error) more();
  });

  async function copy() {
    if (!detail) return;
    const text = tab === "enhanced" ? detail.summary : tab === "notes" ? detail.private_notes : lines.map((l) => `${l.who}: ${l.text}`).join("\n");
    await navigator.clipboard.writeText(text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

{#snippet chips()}
  <span class="pill chip"><Calendar size={14} />{day(detail!.meeting_at)}, {time(detail!.meeting_at)}</span>
  {#if detail!.participants.length}
    <button class="pill chip" aria-expanded={showPeople} onclick={() => (showPeople = !showPeople)}><UsersRound size={14} />{detail!.participants.length}</button>
  {/if}
{/snippet}
{#snippet tools()}
  <button class="pill icon" aria-label="Copy" title="Copy" onclick={copy}>{#if copied}<Check size={15} />{:else}<Copy size={15} />{/if}</button>
{/snippet}

{#if detail}
  <NotePage title={detail.title} bind:tab tabs={["notes", "enhanced", "transcript"]} {chips} {tools}>
    {#if showPeople}<p class="people dim">{detail.participants.map(person).join(", ")}</p>{/if}
    {#if tab === "enhanced"}
      {#if detail.summary}
        <div class="prose">{@html markdown(detail.summary)}</div>
      {:else if writing}
        <p class="card"><i></i>Granola is writing your notes</p>
      {:else}
        <p class="dim gap">There are no enhanced notes for this meeting yet.</p>
        <div><button class="pill" onclick={load}>Check again</button></div>
      {/if}
    {:else if tab === "notes"}
      {#if detail.private_notes}
        <div class="prose mine">{@html markdown(detail.private_notes)}</div>
      {:else}
        <p class="dim">{detail.captured_by_me ? "You didn't write any notes in this meeting." : "Only the person who recorded this meeting can see its private notes."}</p>
      {/if}
    {:else if !canRead}
      <p class="dim">Transcripts need a paid Granola plan.</p>
    {:else}
      <Transcript {lines} />
      {#if missing}<p class="dim">{missing}</p>
      {:else if busy}<p class="dim">Loading…</p>
      {:else if next !== null}<div><button class="pill" onclick={more}>{error ? "Try again" : "Show more"}</button></div>{/if}
    {/if}
    {#if error}<p class="error gap" role="alert">{error}</p>{/if}
  </NotePage>
  <AskBar about={`This is about my meeting "${detail.title}" on ${detail.meeting_at.slice(0, 10)}.`} />
{:else}
  <div class="column load">
    {#if error}
      <p class="error" role="alert">{error}</p>
      <button class="pill" onclick={load}>Try again</button>
    {:else}<p class="dim">Loading…</p>{/if}
  </div>
{/if}

<style>
  .chip { height: 32px; border-radius: 16px; color: var(--ink-2); }
  .people { margin: -10px 0 20px; user-select: text; }
  .gap { margin-bottom: 12px; }
  .load { padding-top: 24px; display: grid; gap: 12px; justify-items: start; }
  .mine, .mine :global(*) { color: var(--ink); }
  .card { display: flex; align-items: center; gap: 12px; background: var(--raised); border-radius: 10px; padding: 11px 14px; margin: 0 -14px; box-shadow: 0 2px 10px #00000014; color: var(--accent); font-weight: 500; font-size: 13px; }
  .card i { width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--accent); border-right-color: transparent; animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
</style>
