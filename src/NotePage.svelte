<!-- The frame every note shares: title, view switch, chips, body. -->
<script lang="ts" module>
  export type Tab = "notes" | "enhanced" | "transcript";
</script>

<script lang="ts">
  import NotepadText from "@lucide/svelte/icons/notepad-text";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import type { Snippet } from "svelte";

  let { title = $bindable(), editable = false, tab = $bindable(), tabs, onedit, chips, tools, children }: {
    title: string; editable?: boolean; tab: Tab; tabs: Tab[]; onedit?: () => void; chips?: Snippet; tools?: Snippet; children: Snippet;
  } = $props();
  const names = { notes: "My notes", enhanced: "Enhanced", transcript: "Transcript" };
</script>

<div class="scroll">
  <article class="column">
    {#if editable}
      <input class="title serif" aria-label="Title" placeholder="New note" bind:value={title} oninput={onedit} />
    {:else}
      <h1 class="title serif">{title}</h1>
    {/if}
    <div class="bar">
      <div class="switch" role="tablist">
        {#each tabs as t (t)}
          <button role="tab" aria-selected={tab === t} aria-label={names[t]} title={names[t]} onclick={() => (tab = t)}>
            {#if t === "notes"}<NotepadText size={15} />{:else if t === "enhanced"}<Sparkles size={15} />
            {:else}<svg width="15" height="11" viewBox="0 0 15 11" fill="currentColor" aria-hidden="true"><path d="M3.2 0a3.2 3.2 0 0 1 3.2 3.4C6.4 7 4.400 9.900 1.400 11l-.5-1C2.500 9.200 3.500 8 3.800 6.300A3.200 3.200 0 1 1 3.200 0zM11.300 0a3.200 3.200 0 0 1 3.200 3.400c0 3.600-2 6.500-5 7.600l-.5-1c1.600-.8 2.600-2 2.900-3.700A3.200 3.200 0 1 1 11.300 0z" /></svg>{/if}
            {#if tab === t}<span>{names[t]}</span>{/if}
          </button>
        {/each}
      </div>
      {@render chips?.()}
      <span class="gap"></span>
      {@render tools?.()}
    </div>
    {@render children()}
  </article>
</div>

<style>
  .scroll { height: 100%; overflow-y: auto; padding: 16px 0 120px; }
  article { min-height: 100%; display: flex; flex-direction: column; }
  .title { font-size: 28px; line-height: 38px; width: 100%; border: 0; background: none; padding: 0; overflow-wrap: anywhere; }
  input.title { height: 38px; display: block; }
  h1.title { user-select: text; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0 26px; }
  .gap { flex: 1; }
  .switch { display: flex; height: 32px; padding: 2px; border-radius: 16px; background: var(--soft); border: 1px solid var(--soft); }
  .switch button { display: flex; align-items: center; gap: 7px; padding: 0 12px; border-radius: 14px; color: var(--ink-3); border: 1px solid transparent; }
  .switch button:hover { color: var(--ink); }
  .switch button[aria-selected="true"] { background: var(--raised); color: var(--ink); border-color: var(--hairline); font-weight: 500; }
</style>
