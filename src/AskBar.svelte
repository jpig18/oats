<script lang="ts">
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import X from "@lucide/svelte/icons/x";
  import { api, markdown } from "./api";

  /** `about` is put in front of each question so chat on a note stays on that note. */
  let { about = "", placeholder = "Ask anything" }: { about?: string; placeholder?: string } = $props();
  let question = $state("");
  let turns = $state<{ q: string; a: string; failed?: boolean }[]>([]);
  let busy = $state(false);
  let panel = $state<HTMLElement>();

  async function ask(e: SubmitEvent) {
    e.preventDefault();
    const q = question.trim();
    if (!q || busy) return;
    question = "";
    busy = true;
    const at = turns.push({ q, a: "" }) - 1;
    try {
      turns[at].a = (await api.ask(about ? `${about}\n\n${q}` : q)) || "No answer came back.";
    } catch (err) {
      turns[at] = { q, a: String(err), failed: true };
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    turns.at(-1)?.a;
    panel?.scrollTo(0, panel.scrollHeight);
  });
</script>

<div class="dock">
  {#if turns.length}
    <div class="panel">
      <button class="x" aria-label="Close chat" onclick={() => (turns = [])}><X size={15} /></button>
      <div class="turns" bind:this={panel} aria-live="polite">
        {#each turns as t, i (i)}
          <p class="q">{t.q}</p>
          {#if t.failed}<p class="error">{t.a}</p>
          {:else if t.a}<div class="prose">{@html markdown(t.a)}</div>
          {:else}<p class="dim">Looking through your meetings…</p>{/if}
        {/each}
      </div>
    </div>
  {/if}
  <form onsubmit={ask}>
    <input aria-label={placeholder} placeholder={turns.length ? "Continue chat" : placeholder} bind:value={question} />
    {#if question.trim()}<button class="pill dark icon" aria-label="Ask" disabled={busy}><ArrowUp size={16} /></button>{/if}
  </form>
</div>

<style>
  .dock { position: absolute; left: 0; right: 0; bottom: 20px; width: min(672px, 100% - 40px); margin: 0 auto; }
  form {
    display: flex; align-items: center; height: 56px; padding: 0 12px 0 21px; border-radius: 28px;
    background: var(--raised); border: 1px solid var(--hairline); box-shadow: 0 6px 20px #00000012, 0 1px 3px #0000000d;
  }
  input { flex: 1; min-width: 0; border: 0; background: none; font-size: 15px; height: 100%; }
  .panel {
    position: relative; margin-bottom: 8px; border-radius: 20px; background: var(--raised); border: 1px solid var(--hairline);
    box-shadow: 0 10px 34px #0000001f;
  }
  .turns { max-height: min(52vh, 460px); overflow-y: auto; padding: 18px 44px 18px 22px; }
  .q { font-weight: 600; margin: 16px 0 6px; user-select: text; }
  .q:first-child { margin-top: 0; }
  .x { position: absolute; top: 12px; right: 12px; width: 26px; height: 26px; border-radius: 13px; display: grid; place-items: center; color: var(--ink-3); z-index: 1; }
  .x:hover { background: var(--soft); }
</style>
