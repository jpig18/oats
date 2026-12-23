<script lang="ts" module>
  export type Line = { key: string | number; me: boolean; who: string; at: string; text: string };
</script>

<script lang="ts">
  let { lines }: { lines: Line[] } = $props();
</script>

<ol>
  {#each lines as l, i (l.key)}
    <li class={{ me: l.me, first: lines[i - 1]?.who !== l.who }}>
      {#if lines[i - 1]?.who !== l.who}<span class="who">{l.who}</span>{/if}
      <span class="at">{l.at}</span>
      <p>{l.text}</p>
    </li>
  {/each}
</ol>

<style>
  ol { list-style: none; padding: 0; margin: 0; }
  li { position: relative; margin-bottom: 7px; }
  li.first:not(:first-child) { margin-top: 20px; }
  .who { display: block; font-size: 13px; color: var(--ink-3); margin: 0 0 5px 2px; }
  .me .who { color: var(--accent); }
  .at { position: absolute; right: calc(100% + 12px); bottom: 10px; font: 11.5px/20px var(--mono); color: var(--ink-4); white-space: nowrap; }
  p { background: var(--bubble); border-radius: 10px; padding: 10px 14px; font-size: 14.5px; line-height: 21px; overflow-wrap: anywhere; user-select: text; cursor: text; }
  .me p { background: var(--bubble-me); }
  @media (max-width: 800px) { .at { position: static; margin-left: 2px; } }
</style>
