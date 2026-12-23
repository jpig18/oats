<script lang="ts">
  /** Dancing bars that follow the real loudness. */
  let { level }: { level: number } = $props();
  const shape = [0.45, 0.8, 1, 0.55, 0.85, 0.4];
  const loud = $derived(Math.max(0, Math.min(1, (20 * Math.log10(level + 1e-5) + 58) / 42)));
</script>

<span class="bars" aria-hidden="true">
  {#each shape as s, i (i)}<i style:height="{3 + 12 * s * loud}px"></i>{/each}
</span>

<style>
  .bars { display: inline-flex; align-items: center; gap: 2.5px; height: 16px; }
  i { width: 2px; border-radius: 1px; background: var(--bars); transition: height .14s ease-out; }
</style>
