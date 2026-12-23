<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { onMount } from "svelte";
  import { api, type Account, type Status } from "./api";
  import ModelPicker from "./ModelPicker.svelte";

  let { status, account, onchange, onsignout, onclose }: {
    status: Status; account: Account | null; onchange: () => Promise<void>; onsignout: () => Promise<void>; onclose: () => void;
  } = $props();
  let box = $state<HTMLDialogElement>();
  let error = $state("");
  onMount(() => box!.showModal());

  const languages = [
    ["auto", "Detect automatically"], ["en", "English"], ["es", "Spanish"], ["fr", "French"], ["de", "German"], ["it", "Italian"],
    ["pt", "Portuguese"], ["nl", "Dutch"], ["pl", "Polish"], ["uk", "Ukrainian"], ["ja", "Japanese"], ["ko", "Korean"], ["zh", "Chinese"], ["hi", "Hindi"],
  ];
  async function language(code: string) {
    error = "";
    await api.saveSettings({ ...status.settings, language: code }).then(onchange, (e) => (error = String(e)));
  }
</script>

<dialog bind:this={box} {onclose} aria-label="Settings">
  <button class="x" aria-label="Close settings" onclick={() => box?.close()}><X size={16} /></button>
  <h1 class="serif">Settings</h1>
  <h2>Speech model</h2>
  <p class="dim">Runs on this computer. Downloaded once from Hugging Face.</p>
  <section><ModelPicker {status} {onchange} /></section>
  <h2>Language</h2>
  <section class="row">
    <label for="language">Meeting language</label>
    <select id="language" value={status.settings.language} onchange={(e) => language(e.currentTarget.value)}>
      {#each languages as [code, name] (code)}<option value={code}>{name}</option>{/each}
    </select>
  </section>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if status.signed_in}
    <h2>Granola account</h2>
    <section class="row">
      <span>{account?.email ?? "Signed in"}<br /><span class="dim">{account?.workspace ?? ""}</span></span>
      <button class="pill" onclick={onsignout}>Sign out</button>
    </section>
  {/if}
  <p class="dim foot">Oats is an independent open source app. It isn't made or endorsed by Granola.</p>
</dialog>

<style>
  dialog { width: min(560px, 100vw - 48px); max-height: calc(100vh - 80px); padding: 26px 30px; }
  .x { position: absolute; top: 14px; right: 14px; width: 30px; height: 30px; border-radius: 15px; display: grid; place-items: center; color: var(--ink-3); }
  .x:hover { background: var(--soft); }
  h1 { font-size: 24px; line-height: 32px; }
  h2 { font-size: 14px; font-weight: 600; margin: 22px 0 2px; }
  section { background: var(--raised); border: 1px solid var(--hairline); border-radius: 12px; padding: 0 14px; margin-top: 8px; }
  .row { display: flex; align-items: center; justify-content: space-between; min-height: 48px; padding: 8px 14px; font-weight: 500; }
  .row .dim { font-weight: 430; font-size: 13px; }
  select { appearance: none; background: var(--soft); border: 0; border-radius: 14px; height: 28px; padding: 0 14px; font-weight: 500; }
  .foot { font-size: 12px; margin-top: 22px; }
</style>
