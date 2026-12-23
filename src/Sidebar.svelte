<script lang="ts">
  import Folder from "@lucide/svelte/icons/folder";
  import House from "@lucide/svelte/icons/house";
  import Lock from "@lucide/svelte/icons/lock";
  import PanelLeft from "@lucide/svelte/icons/panel-left";
  import Search from "@lucide/svelte/icons/search";
  import Settings from "@lucide/svelte/icons/settings";
  import UsersRound from "@lucide/svelte/icons/users-round";
  import type { Account, Folder as FolderType } from "./api";
  import Lights from "./Lights.svelte";
  import Mark from "./Mark.svelte";

  let { place, folders, account, signedIn, ongo, onsearch, onsettings, onhide }: {
    place: string; folders: FolderType[]; account: Account | null; signedIn: boolean;
    ongo: (place: string, title: string | null) => void; onsearch: () => void; onsettings: () => void; onhide: () => void;
  } = $props();
  const mine = $derived(folders.filter((f) => !f.shared));
  const team = $derived(folders.filter((f) => f.shared));
</script>

{#snippet folder(f: FolderType)}
  <button class={["item sub", place === f.id && "on"]} onclick={() => ongo(f.id, f.title)}><Folder size={14} fill="currentColor" strokeWidth={1.5} /><span>{f.title}</span></button>
{/snippet}

<aside>
  <div class="top" data-tauri-drag-region>
    <Lights />
    <button class="tool" aria-label="Hide sidebar" title="Hide sidebar" onclick={onhide}><PanelLeft size={16} /></button>
  </div>
  {#if signedIn}
    <button class="search" onclick={onsearch}><Search size={14} />Search<kbd>Ctrl K</kbd></button>
  {/if}
  <nav>
    <button class={["item", place === "home" && "on"]} onclick={() => ongo("home", null)}><House size={15} /><span>Home</span></button>
    {#if signedIn}
      <button class={["item", place === "shared" && "on"]} onclick={() => ongo("shared", "Shared with me")}><UsersRound size={15} /><span>Shared with me</span></button>
      <h2>Spaces</h2>
      <button class={["item space", place === "mine" && "on"]} onclick={() => ongo("mine", "My notes")}><i class="tile"><Lock size={12} strokeWidth={2.5} /></i><span>My notes</span></button>
      {#each mine as f (f.id)}{@render folder(f)}{/each}
      {#if account?.workspace}
        <button class={["item space", place === "team" && "on"]} onclick={() => ongo("team", account!.workspace)}><i class="tile dark">{account.workspace[0]}</i><span>{account.workspace}</span></button>
        {#each team as f (f.id)}{@render folder(f)}{/each}
      {/if}
    {/if}
  </nav>
  <button class="me" onclick={onsettings} aria-label="Settings">
    <i class="tile dark"><Mark size={14} /></i><span>{account?.workspace || "Oats"}</span><Settings size={14} />
  </button>
</aside>

<style>
  aside { width: 200px; flex: none; background: light-dark(#f0f1eb, #212121); border-right: 1px solid var(--hairline); display: flex; flex-direction: column; padding: 0 8px; min-height: 0; }
  .top { height: 44px; display: flex; align-items: center; gap: 18px; padding: 0 7px; flex: none; }
  .tool { width: 26px; height: 26px; display: grid; place-items: center; border-radius: 7px; color: var(--ink-3); }
  .tool:hover { background: var(--soft); }
  .search { display: flex; align-items: center; gap: 8px; height: 28px; margin: 6px 0 8px; padding: 0 10px; border: 1px solid var(--hairline); border-radius: 14px; color: var(--ink-3); font-size: 13px; flex: none; }
  .search:hover { background: var(--soft); }
  kbd { margin-left: auto; font: inherit; font-size: 11px; }
  nav { flex: 1; overflow-y: auto; min-height: 0; padding-bottom: 12px; }
  h2 { font-size: 12.5px; font-weight: 500; color: var(--ink-3); margin: 18px 4px 6px; }
  .item { display: flex; align-items: center; gap: 8px; width: 100%; height: 28px; padding: 0 7px; border-radius: 8px; color: var(--ink-2); font-weight: 500; font-size: 13.5px; text-align: left; }
  .item:hover { background: var(--soft); }
  .item.on { background: light-dark(#625a221a, #ffffff17); }
  .item.on { color: var(--ink); }
  .item span, .me span { overflow: hidden; text-overflow: ellipsis; }
  .item :global(svg) { flex: none; color: var(--ink-3); }
  .sub { padding-left: 16px; font-size: 13px; }
  .space { height: 32px; padding-left: 3px; margin-top: 2px; }
  .tile { width: 22px; height: 22px; border-radius: 6px; border: 1px solid var(--hairline); background: var(--soft); display: grid; place-items: center; flex: none; font: 600 12px/1 inherit; }
  .tile.dark { background: #292929; color: #fcfcf8; border-color: transparent; font-style: normal; font-size: 12px; font-weight: 600; }
  .tile.dark :global(svg) { color: inherit; }
  .me { display: flex; align-items: center; gap: 8px; height: 46px; padding: 0 3px; border-top: 1px solid var(--hairline); font-weight: 600; font-size: 13.5px; flex: none; }
  .me span { flex: 1; text-align: left; }
  .me > :global(svg) { color: var(--ink-3); margin-right: 5px; }
</style>
