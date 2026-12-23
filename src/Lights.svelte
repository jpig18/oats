<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  const win = getCurrentWindow();
</script>

<div class="lights">
  <button class="close" aria-label="Close" onclick={() => win.close()}>×</button>
  <button class="min" aria-label="Minimize" onclick={() => win.minimize()}>−</button>
  <button class="max" aria-label="Maximize" onclick={() => win.toggleMaximize()}>+</button>
</div>

<style>
  .lights { display: flex; gap: 8px; }
  button { width: 12px; height: 12px; border-radius: 50%; font: 700 11px/11px system-ui; color: transparent; }
  .lights:hover button { color: #0009; }
  .close { background: #ff5f57; }
  .min { background: #febc2e; }
  .max { background: #28c840; }
</style>
