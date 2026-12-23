<!-- A finished recording that isn't (fully) in Granola yet. -->
<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { api, clock, day, type Recording } from "./api";
  import NotePage, { type Tab } from "./NotePage.svelte";
  import Transcript from "./Transcript.svelte";

  let { recording, sending, signedIn, canCreate, onsend, onremove }: {
    recording: Recording; sending: boolean; signedIn: boolean; canCreate: boolean;
    onsend: (id: string) => void; onremove: (id: string) => void;
  } = $props();

  let title = $state(untrack(() => recording.title));
  let notes = $state(untrack(() => recording.notes));
  let tab = $state<Tab>("notes");
  let confirming = $state(false);
  let problem = $state("");
  let dirty = false;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  function changed() {
    dirty = true;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(save, 600);
  }
  async function save() {
    clearTimeout(saveTimer);
    if (!dirty) return;
    dirty = false;
    await api.update(recording.id, title, notes).catch((e) => (problem = String(e)));
  }
  onDestroy(() => void save());

  const lines = $derived(
    recording.segments.map((s) => ({ key: s.id, me: s.source === "mic", who: s.source === "mic" ? "You" : "Them", at: clock(s.start_ms), text: s.text })),
  );
  const reason = $derived(
    problem ||
      (!recording.segments.length ? "No speech was heard, so there's no transcript to send."
        : !signedIn ? "Sign in to Granola to send this."
        : !canCreate ? "Your Granola plan doesn't let other apps create notes. The transcript stays here."
        : (recording.error ?? "")),
  );
</script>

{#snippet chips()}<span class="pill chip">{day(recording.started_at)}</span>{/snippet}
{#snippet tools()}
  {#if confirming}
    <button class="pill danger" onclick={() => { dirty = false; clearTimeout(saveTimer); onremove(recording.id); }}>Delete for good</button>
    <button class="pill" onclick={() => (confirming = false)}>Keep it</button>
  {:else if !sending}
    <button class="pill" onclick={() => (confirming = true)}>Delete</button>
    <button class="pill dark" disabled={!signedIn || !canCreate || !recording.segments.length} onclick={async () => { await save(); onsend(recording.id); }}>Send to Granola</button>
  {/if}
{/snippet}

<NotePage bind:title editable={!sending} bind:tab tabs={["notes", "transcript"]} onedit={changed} {chips} {tools}>
  {#if sending}<p class="card"><i></i>Sending to Granola</p>
  {:else if reason}<p class="error reason">{reason}</p>{/if}
  {#if tab === "notes"}
    <textarea aria-label="My notes" placeholder="Write notes…" bind:value={notes} oninput={changed} disabled={sending}></textarea>
  {:else}
    <Transcript {lines} />
  {/if}
</NotePage>

<style>
  .chip { height: 32px; border-radius: 16px; }
  .reason { margin-bottom: 18px; }
  textarea { flex: 1; min-height: 240px; border: 0; background: none; resize: none; padding: 0; font-size: 15px; line-height: 24px; user-select: text; cursor: text; }
  .card { display: flex; align-items: center; gap: 12px; background: var(--raised); border-radius: 10px; padding: 11px 14px; margin: 0 -14px 20px; box-shadow: 0 2px 10px #00000014; color: var(--accent); font-weight: 500; font-size: 13px; }
  .card i { width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--accent); border-right-color: transparent; animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
</style>
