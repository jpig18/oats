<script lang="ts">
  import { api, type Status } from "./api";
  import Mark from "./Mark.svelte";
  import ModelPicker from "./ModelPicker.svelte";

  let { status, ready, onchange, onskip, ondone }: {
    status: Status; ready: boolean; onchange: () => Promise<void>; onskip: () => void; ondone: () => void;
  } = $props();
  let waiting = $state(false);
  let error = $state("");
  // Which step to open on; moving on is the person's choice.
  let step = $state<"account" | "speech">("account");
  $effect(() => {
    if (status.signed_in) step = "speech";
  });

  async function signIn() {
    waiting = true;
    error = "";
    try {
      await api.signIn();
      await onchange();
    } catch (e) {
      if (!String(e).includes("cancelled")) error = String(e);
    } finally {
      waiting = false;
    }
  }
</script>

<div class="stage">
  <section>
    {#if step === "account"}
      <Mark size={48} />
      <h1 class="serif">Welcome to Oats</h1>
      <p class="dim">Use your <b>Granola account</b> to get started.</p>
      {#if waiting}
        <p class="dim">Finish signing in with your browser.</p>
        <button class="pill wide" onclick={() => api.cancelSignIn()}>Cancel</button>
      {:else}
        <button class="pill wide" onclick={signIn}>Sign in to Granola</button>
        <button class="skip" onclick={onskip}>Use without an account</button>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <p class="foot dim">Oats is an independent open source app. It isn't made or endorsed by Granola.</p>
    {:else}
      <div class="left">
        <h1 class="serif">Choose how Oats transcribes your meetings</h1>
        <p class="dim">Speech is turned into text on this computer. Audio is never saved or uploaded. Pick a model to download once.</p>
        <ModelPicker {status} {onchange} />
        <div class="next"><button class="pill dark" disabled={!ready} onclick={ondone}>Continue</button></div>
      </div>
    {/if}
  </section>
</div>

<style>
  .stage { flex: 1; display: grid; place-items: center; padding: 0 24px 40px; overflow: auto; }
  section {
    width: min(480px, 100%); min-height: 460px; background: var(--raised); border: 1px solid var(--hairline); border-radius: 16px;
    display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 40px 52px; text-align: center; gap: 14px;
  }
  h1 { font-size: 28px; line-height: 36px; margin-top: 10px; text-wrap: balance; }
  b { font-weight: 600; }
  .wide { width: 100%; height: 38px; border-radius: 19px; margin-top: 12px; }
  .skip { color: var(--ink-3); text-decoration: underline; text-underline-offset: 2px; font-size: 13px; }
  .foot { font-size: 12px; line-height: 16px; margin-top: 18px; }
  .left { text-align: left; width: 100%; }
  .left h1 { font-size: 24px; line-height: 31px; margin: 0 0 10px; }
  .left p { margin-bottom: 14px; }
  .next { display: flex; justify-content: flex-end; margin-top: 18px; }
</style>
