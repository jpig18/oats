<script lang="ts">
  import { day, time, type Meeting, type MeetingList, type Recording } from "./api";
  import AskBar from "./AskBar.svelte";
  import NoteRow from "./NoteRow.svelte";

  let { title, list, pending, sending, loading, error, recording, signedIn, onopen, onpending, onstart, onmore, onsignin, onretry }: {
    /** null on Home, which shows the calendar instead of a heading. */
    title: string | null; list: MeetingList; pending: Recording[]; sending: string[]; loading: boolean; error: string; recording: boolean; signedIn: boolean;
    onopen: (id: string) => void; onpending: (id: string) => void; onstart: (title: string) => void; onmore: () => void; onsignin: () => void; onretry: () => void;
  } = $props();

  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  function group(items: Meeting[]) {
    const out: { key: string; items: Meeting[] }[] = [];
    for (const m of items) {
      const key = day(m.meeting_at);
      if (out.at(-1)?.key === key) out.at(-1)!.items.push(m);
      else out.push({ key, items: [m] });
    }
    return out;
  }
  const upcoming = $derived(group(list.upcoming.filter((m) => !m.ends_at || +new Date(m.ends_at) > now)));
  const past = $derived(group(list.past));
  /** From five minutes before the start, a meeting can be joined. */
  const due = (m: Meeting) => +new Date(m.meeting_at) - 300_000 <= now;
  /** "4:00 – 5:00 PM", or "11:30 AM – 12:15 PM" when the half of the day changes. */
  function range(m: Meeting) {
    const start = time(m.meeting_at);
    if (!m.ends_at || m.ends_at === m.meeting_at) return start;
    const end = time(m.ends_at);
    const half = end.match(/\s?[AP]M$/)?.[0];
    return `${half && start.endsWith(half) ? start.slice(0, -half.length) : start} – ${end}`;
  }
  const part = (iso: string, o: Intl.DateTimeFormatOptions) => new Date(iso).toLocaleDateString(undefined, o);
</script>

<div class="scroll">
  <div class="column">
    {#if title}
      <h1 class="serif">{title}</h1>
    {:else if upcoming.length}
      <h1 class="serif">Coming up</h1>
      <section class="card">
        {#each upcoming as d (d.key)}
          <div class="day">
            <span class="serif num">{part(d.items[0].meeting_at, { day: "numeric" })}</span>
            <span class="month">{part(d.items[0].meeting_at, { month: "long" })}{#if d.key === "Today"}<i></i>{/if}<br /><span class="dim">{part(d.items[0].meeting_at, { weekday: "short" })}</span></span>
            <div class="events">
              {#each d.items as m (m.id)}
                <div class="event">
                  <span class="bar"></span>
                  <span class="text"><span class="name">{m.title}</span><span class={due(m) ? "now" : "dim"}>{due(m) ? "Now · " : ""}{range(m)}</span></span>
                  {#if !recording}<button class={["pill dark", !due(m) && "early"]} onclick={() => onstart(m.title)}>Start now</button>{/if}
                </div>
              {/each}
            </div>
          </div>
        {/each}
      </section>
    {:else if signedIn && !loading && !error}
      <h1 class="serif">Coming up</h1>
      <section class="card none dim">Nothing on your calendar in the next few days.</section>
    {:else}
      <h1 class="serif">Home</h1>
    {/if}

    {#if pending.length && !title}
      <h2>On this computer</h2>
      {#each pending as r (r.id)}
        <button class="local" onclick={() => onpending(r.id)}>
          <span>{r.title}</span><span class="dim">{sending.includes(r.id) ? "Sending to Granola…" : "Not in Granola yet"}</span>
        </button>
      {/each}
    {/if}

    {#each past as g, i (i)}
      <h2>{g.key}</h2>
      {#each g.items as m (m.id)}<NoteRow meeting={m} {onopen} />{/each}
    {/each}

    {#if error}
      <p class="error note" role="alert">{error}</p>
      <button class="pill" onclick={onretry}>Try again</button>
    {:else if !signedIn}
      <p class="dim note">Sign in to see your Granola meetings here. You can record without an account and send notes later.</p>
      <button class="pill dark" onclick={onsignin}>Sign in to Granola</button>
    {:else if loading}
      <p class="dim note">Loading…</p>
    {:else if list.next_cursor}
      <button class="pill more" onclick={onmore}>Show more</button>
    {:else if !past.length}
      <p class="dim note">No notes here yet.</p>
    {/if}
  </div>
</div>
{#if signedIn}<AskBar />{/if}

<style>
  .scroll { height: 100%; overflow-y: auto; padding: 8px 0 110px; }
  h1 { font-size: 24px; line-height: 32px; margin-bottom: 14px; }
  h2 { font-size: 13px; line-height: 18px; font-weight: 500; color: var(--ink-3); margin: 32px 0 8px; }
  .card { background: var(--raised); border: 1px solid var(--hairline); border-radius: 16px; margin: 0 -9px; padding: 0 16px; }
  .none { padding: 22px 16px; }
  .day { display: grid; grid-template-columns: auto minmax(0, 116px) minmax(0, 1fr); column-gap: 8px; padding: 14px 0; }
  .day + .day { border-top: 1px dashed var(--hairline); }
  .num { font-size: 28px; line-height: 30px; min-width: 34px; }
  .month { font-size: 12px; line-height: 13px; font-weight: 500; padding-top: 3px; }
  .month .dim { font-weight: 430; }
  .month i { display: inline-block; width: 5px; height: 5px; border-radius: 50%; background: #bd4a30; margin-left: 5px; vertical-align: 2px; }
  .events { display: grid; gap: 14px; }
  .event { display: flex; align-items: center; gap: 12px; min-height: 34px; }
  .bar { width: 3px; height: 28px; border-radius: 2px; background: #9fe0e8; flex: none; }
  .text { flex: 1; min-width: 0; display: grid; }
  .text > span { font-size: 12.5px; line-height: 16px; }
  .text .name { font-size: 14px; line-height: 19px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .now { color: var(--accent); font-weight: 500; }
  .early { opacity: 0; }
  .event:hover .early, .early:focus-visible { opacity: 1; }
  .local { display: flex; justify-content: space-between; gap: 16px; width: calc(100% + 16px); margin: 0 -8px; padding: 9px 8px; border-radius: 10px; font-weight: 500; }
  .local:hover { background: var(--soft); }
  .local .dim { font-weight: 430; font-size: 13px; }
  .note { margin: 32px 0 12px; }
  .more { margin-top: 20px; }
</style>
