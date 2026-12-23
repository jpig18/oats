<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import House from "@lucide/svelte/icons/house";
  import PanelLeft from "@lucide/svelte/icons/panel-left";
  import Plus from "@lucide/svelte/icons/plus";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { api, type Account, type Folder, type MeetingList, type Recording, type Scope, type Status } from "./api";
  import Bars from "./Bars.svelte";
  import Home from "./Home.svelte";
  import Lights from "./Lights.svelte";
  import Live from "./Live.svelte";
  import Meeting from "./Meeting.svelte";
  import Pending from "./Pending.svelte";
  import SearchDialog from "./SearchDialog.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import Sidebar from "./Sidebar.svelte";
  import Welcome from "./Welcome.svelte";

  type View = { name: "welcome" } | { name: "list" } | { name: "live" } | { name: "meeting"; id: string } | { name: "pending"; id: string };
  const nothing: MeetingList = { upcoming: [], past: [], next_cursor: null };

  let status = $state<Status | null>(null);
  let account = $state<Account | null>(null);
  let folders = $state<Folder[]>([]);
  let list = $state<MeetingList>(nothing);
  let pending = $state<Recording[]>([]);
  let live = $state<Recording | null>(null);
  let view = $state<View>({ name: "list" });
  let place = $state("home");
  let heading = $state<string | null>(null);
  let loading = $state(false);
  let listError = $state("");
  let toast = $state("");
  let starting = $state(false);
  let sending = $state<string[]>([]);
  let dialog = $state<"" | "search" | "settings">("");
  let sidebar = $state(true);
  let maximized = $state(false);
  let noteUrl = $state<string | null>(null);
  let request = 0;

  const signedIn = $derived(status?.signed_in ?? false);
  const ready = $derived(status?.models.find((m) => m.id === status!.settings.model)?.installed ?? false);
  const willSend = $derived(signedIn && account?.can_create !== false);
  const pendingOpen = $derived.by(() => {
    const v = view;
    return v.name === "pending" ? pending.find((r) => r.id === v.id) : undefined;
  });
  /** Granola marks notes by who captured them, so "shared" is everything else. */
  const shown = $derived(place === "shared" ? { ...list, past: list.past.filter((m) => !m.captured_by_me) } : list);

  function scope(): Scope {
    if (place === "home" || place === "shared") return { kind: "home" };
    if (place === "mine" || place === "team") return { kind: place };
    return { kind: "folder", id: place };
  }

  async function refresh() {
    status = await api.status();
    pending = await api.pending();
  }

  async function load(more = false) {
    if (!status?.signed_in) return;
    const mine = ++request;
    loading = true;
    listError = "";
    try {
      const page = await api.meetings(scope(), undefined, more ? (list.next_cursor ?? undefined) : undefined);
      if (mine !== request) return;
      list = more ? { ...page, upcoming: list.upcoming, past: [...list.past, ...page.past] } : page;
    } catch (e) {
      if (mine !== request) return;
      listError = String(e);
      // The session may have ended for good; offer sign-in if so.
      status = await api.status();
    } finally {
      if (mine === request) loading = false;
    }
  }

  async function loadAccount() {
    if (!status?.signed_in) return;
    [account, folders] = await Promise.all([api.account().catch(() => null), api.folders().catch(() => [])]);
  }

  async function changed() {
    const before = signedIn;
    await refresh();
    if (signedIn && !before) {
      load();
      loadAccount();
      if (ready && view.name === "welcome") view = { name: "list" };
    }
  }

  async function signOut() {
    dialog = "";
    await api.signOut();
    request++;
    [account, folders, list, place, heading] = [null, [], nothing, "home", null];
    await refresh();
    if (!live) view = { name: "welcome" };
  }

  function go(to: string, title: string | null) {
    if (to !== place) list = nothing;
    [place, heading, view] = [to, title, { name: "list" }];
    load();
  }

  function open(id: string) {
    dialog = "";
    view = { name: "meeting", id };
  }

  function show(message: string) {
    toast = message;
    setTimeout(() => toast === message && (toast = ""), 6000);
  }

  async function start(title = "") {
    if (live) return void (view = { name: "live" });
    if (starting) return;
    if (!ready) return void (dialog = "settings");
    starting = true;
    try {
      live = await api.start(title);
      view = { name: "live" };
    } catch (e) {
      show(String(e));
    } finally {
      starting = false;
    }
  }

  async function send(id: string) {
    sending = [...sending, id];
    try {
      const rec = await api.upload(id);
      if (view.name === "pending" && view.id === id) view = rec.upload.meeting_id ? { name: "meeting", id: rec.upload.meeting_id } : { name: "list" };
      load();
    } catch {
      // The reason is stored on the recording and shown there.
    } finally {
      sending = sending.filter((s) => s !== id);
      await refresh();
    }
  }

  async function stopped(rec: Recording) {
    const watching = view.name === "live";
    live = null;
    await refresh();
    if (watching) view = { name: "pending", id: rec.id };
    if (willSend && rec.segments.length) send(rec.id);
  }

  async function remove(id: string) {
    await api.remove(id).catch((e) => show(String(e)));
    view = { name: "list" };
    await refresh();
  }

  onMount(() => {
    const win = getCurrentWindow();
    const sized = async () => (maximized = await win.isMaximized());
    window.addEventListener("resize", sized);
    sized();
    (async () => {
      await refresh();
      live = status!.active;
      if (live) view = { name: "live" };
      else if (!signedIn || !ready) view = { name: "welcome" };
      await Promise.all([load(), loadAccount()]);
    })().catch((e) => show(String(e)));
    const blocked = listen("close-blocked", () => {
      view = { name: "live" };
      show("Stop transcribing before closing Oats.");
    });
    return () => {
      window.removeEventListener("resize", sized);
      blocked.then((off) => off());
    };
  });

  function keys(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || view.name === "welcome") return;
    if (e.key === "k" && signedIn) dialog = "search";
    else if (e.key === "n") start();
    else if (e.key === ",") dialog = "settings";
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={keys} />

<div class={["window", maximized && "full"]}>
  {#if view.name === "list" && sidebar}
    <Sidebar {place} {folders} {account} {signedIn} ongo={go} onsearch={() => (dialog = "search")} onsettings={() => (dialog = "settings")} onhide={() => (sidebar = false)} />
  {/if}
  <div class="main">
    <header data-tauri-drag-region>
      {#if view.name !== "list" || !sidebar}<Lights />{/if}
      {#if view.name === "list" && !sidebar}
        <button class="tool" aria-label="Show sidebar" title="Show sidebar" onclick={() => (sidebar = true)}><PanelLeft size={16} /></button>
      {:else if view.name !== "list" && view.name !== "welcome"}
        <button class="pill back" aria-label="Home" title="Home" onclick={() => { view = { name: "list" }; load(); }}><ChevronLeft size={14} /><House size={14} /></button>
      {/if}
      <span class="gap" data-tauri-drag-region></span>
      {#if live && view.name !== "live"}
        <button class="pill" onclick={() => (view = { name: "live" })}><Bars level={0.05} />{live.title}</button>
      {:else if view.name === "list" && status}
        <button class="pill" disabled={starting} onclick={() => start()}><Plus size={14} />{starting ? "Starting…" : "New note"}</button>
      {:else if view.name === "meeting" && noteUrl}
        <button class="pill" onclick={() => api.openNote(noteUrl!).catch((e) => show(String(e)))}>Open in Granola</button>
      {/if}
    </header>
    <main>
      {#if view.name === "welcome" && status}
        <Welcome {status} {ready} onchange={changed} onskip={() => (view = { name: "list" })} ondone={() => (view = { name: "list" })} />
      {:else if view.name === "live" && live}
        <Live bind:recording={live} {willSend} onstopped={stopped} />
      {:else if view.name === "meeting"}
        {#key view.id}<Meeting id={view.id} canRead={account?.can_read_transcripts !== false} bind:url={noteUrl} />{/key}
      {:else if view.name === "pending" && pendingOpen}
        {#key pendingOpen.id}
          <Pending recording={pendingOpen} sending={sending.includes(pendingOpen.id)} {signedIn} canCreate={account?.can_create !== false} onsend={send} onremove={remove} />
        {/key}
      {:else if status}
        <Home title={heading} list={shown} {pending} {sending} {loading} error={listError} recording={!!live} {signedIn}
          onopen={open} onpending={(id) => (view = { name: "pending", id })} onstart={start} onmore={() => load(true)}
          onsignin={() => (view = { name: "welcome" })} onretry={() => load()} />
      {/if}
    </main>
  </div>
  {#if toast}<p class="toast" role="alert">{toast}</p>{/if}
</div>

{#if dialog === "search"}<SearchDialog onopen={open} onclose={() => (dialog = "")} />{/if}
{#if dialog === "settings" && status}<SettingsDialog {status} {account} onchange={changed} onsignout={signOut} onclose={() => (dialog = "")} />{/if}

<style>
  .window { position: relative; height: 100%; display: flex; background: var(--surface); border-radius: 12px; overflow: hidden; }
  .window::after { content: ""; position: absolute; inset: 0; border: 1px solid var(--hairline); border-radius: inherit; pointer-events: none; }
  .window.full { border-radius: 0; }
  .window.full::after { display: none; }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  header { height: 44px; flex: none; display: flex; align-items: center; gap: 14px; padding: 0 10px 0 15px; }
  .gap { flex: 1; align-self: stretch; }
  .tool { width: 26px; height: 26px; display: grid; place-items: center; border-radius: 7px; color: var(--ink-3); }
  .tool:hover { background: var(--soft); }
  .back { gap: 1px; padding: 0 9px 0 6px; color: var(--ink-2); }
  main { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .toast { position: absolute; left: 50%; bottom: 92px; transform: translateX(-50%); background: #363635; color: #fcfcf8; padding: 9px 16px; border-radius: 12px; max-width: 80%; z-index: 5; }
</style>
