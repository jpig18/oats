<script lang="ts">
  import Lock from "@lucide/svelte/icons/lock";
  import { people, time, type Meeting } from "./api";

  let { meeting, when, onopen }: { meeting: Meeting; when?: string; onopen: (id: string) => void } = $props();

  const who = $derived(people(meeting));
  const letter = $derived((who.match(/\p{L}/u) ?? meeting.title.match(/\p{L}/u) ?? ["·"])[0].toUpperCase());
  const tints = ["gold", "gray", "pink", "purple", "blue", "green"];
  const tint = $derived(tints[letter.charCodeAt(0) % tints.length]);
</script>

<button class="note" onclick={() => onopen(meeting.id)}>
  <span class={["tile", "serif", tint]}>{letter}</span>
  <span class="text"><span class="title">{meeting.title}</span><span class="who">{who}</span></span>
  {#if meeting.captured_by_me && !meeting.in_workspace}<Lock size={12} strokeWidth={2.4} aria-label="Private" />{/if}
  <span class="when">{when ?? time(meeting.meeting_at)}</span>
</button>

<style>
  .note {
    display: flex; align-items: center; gap: 8px; width: calc(100% + 16px); margin: 0 -8px; padding: 5px 8px;
    border-radius: 10px; text-align: left; color: var(--ink-3);
  }
  .note:hover { background: var(--soft); }
  .tile { width: 28px; height: 28px; border-radius: 6px; display: grid; place-items: center; font-size: 16px; border: 1px solid #0000000f; margin-right: 8px; flex: none; }
  .text { flex: 1; min-width: 0; display: grid; }
  .title, .who { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .title { color: var(--ink); font-weight: 500; line-height: 19px; }
  .who { font-size: 12.5px; line-height: 16px; min-height: 16px; }
  .when { font-size: 13px; font-variant-numeric: tabular-nums; min-width: 58px; text-align: right; }
  .gold { background: #ffeaa6; color: #8b4e23; }
  .gray { background: #d5d5d2; color: #4e4d4b; }
  .pink { background: #ffdef6; color: #a42962; }
  .purple { background: #e8e4f3; color: #3e49b8; }
  .blue { background: #d2e4f8; color: #3e49b8; }
  .green { background: #e5eacd; color: #5b6f00; }
</style>
