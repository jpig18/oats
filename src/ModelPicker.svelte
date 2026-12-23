<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { api, type Settings, type Status } from "./api";

  let { status, onchange }: { status: Status; onchange: () => Promise<void> } = $props();
  let downloading = $state("");
  let progress = $state(0);
  let error = $state("");

  async function choose(id: string, installed: boolean) {
    error = "";
    try {
      if (!installed) {
        downloading = id;
        progress = 0;
        await api.download(id);
      }
      const settings: Settings = { ...status.settings, model: id };
      await api.saveSettings(settings);
      await onchange();
    } catch (e) {
      error = String(e);
    } finally {
      downloading = "";
    }
  }

  onMount(() => {
    const off = listen<number>("download", (e) => (progress = e.payload));
    return () => void off.then((f) => f());
  });
</script>

{#each status.models as m (m.id)}
  <div class="model">
    <span>{m.label}<small>{m.megabytes} MB</small></span>
    {#if downloading === m.id}
      <progress value={progress} aria-label="Download progress"></progress>
    {:else if m.installed && status.settings.model === m.id}
      <span class="dim">In use</span>
    {:else}
      <button class="pill" disabled={!!downloading} onclick={() => choose(m.id, m.installed)}>{m.installed ? "Use" : "Download"}</button>
    {/if}
  </div>
{/each}
{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .model { display: flex; justify-content: space-between; align-items: center; min-height: 46px; border-bottom: 1px solid var(--hairline); font-weight: 500; }
  .model:last-of-type { border: 0; }
  small { color: var(--ink-3); font-size: 13px; font-weight: 430; margin-left: 8px; }
  progress { accent-color: var(--accent); width: 130px; }
</style>
