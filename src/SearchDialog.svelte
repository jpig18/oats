<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { onMount } from "svelte";
  import { api, day, type Meeting } from "./api";
  import NoteRow from "./NoteRow.svelte";

  let { onopen, onclose }: { onopen: (id: string) => void; onclose: () => void } = $props();
  let box = $state<HTMLDialogElement>();
  let query = $state("");
  let results = $state<Meeting[] | null>(null);
  let error = $state("");
  let busy = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let request = 0;

  onMount(() => box!.showModal());

  function typed() {
    clearTimeout(timer);
    const mine = ++request;
    if (!query.trim()) {
      results = null;
      busy = false;
      return;
    }
    busy = true;
    timer = setTimeout(async () => {
      try {
        const page = await api.meetings({ kind: "home" }, query);
        if (mine === request) [results, error] = [page.past, ""];
      } catch (e) {
        if (mine === request) error = String(e);
      } finally {
        if (mine === request) busy = false;
      }
    }, 300);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={box} {onclose} onclick={(e) => e.target === box && box?.close()} aria-label="Search meetings">
  <label><Search size={16} /><input placeholder="Search meetings" bind:value={query} oninput={typed} /></label>
  {#if error || busy || results}
    <div class="results">
      {#if error}<p class="error">{error}</p>
      {:else if busy && !results}<p class="dim">Searching…</p>
      {:else if !results?.length}<p class="dim">No meetings match.</p>
      {:else}{#each results as m (m.id)}<NoteRow meeting={m} when={day(m.meeting_at)} {onopen} />{/each}{/if}
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(600px, 100vw - 48px); margin-top: 14vh; }
  label { display: flex; align-items: center; gap: 10px; padding: 0 18px; height: 50px; color: var(--ink-3); }
  input { flex: 1; border: 0; background: none; font-size: 15px; color: var(--ink); }
  .results { border-top: 1px solid var(--hairline); padding: 8px 18px; max-height: 52vh; overflow-y: auto; }
  .results p { padding: 10px 0; }
</style>
