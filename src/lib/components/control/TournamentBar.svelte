<script lang="ts">
  import { confirm, open, save } from '@tauri-apps/plugin-dialog';
  import { emit } from '@tauri-apps/api/event';
  import {
    closeTournament,
    loadTournament,
    openProjector,
    renameTournament,
    saveTournamentAs,
  } from '$lib/ipc/commands';
  import { dirtyStore, tournamentStore } from '$lib/stores/tournament.svelte';
  import { designs, themeStore, type Design } from '$lib/stores/theme.svelte';

  let { onNewTournament }: { onNewTournament: () => void } = $props();

  let editingName = $state(false);
  let nameInput = $state('');

  async function handleLoad() {
    const selected = await open({ filters: [{ name: 'Tournament', extensions: ['json'] }] });
    if (typeof selected === 'string') {
      await loadTournament(selected).catch(console.error);
    }
  }

  async function handleSaveAs() {
    const path = await save({ filters: [{ name: 'Tournament', extensions: ['json'] }] });
    if (path) await saveTournamentAs(path).catch(console.error);
  }

  async function handleClose() {
    if (dirtyStore.value) {
      const ok = await confirm('You have unsaved changes. Close without saving?');
      if (!ok) return;
    }
    await closeTournament().catch(console.error);
  }

  function startEditName() {
    nameInput = tournamentStore.value?.name ?? '';
    editingName = true;
  }

  async function commitName() {
    editingName = false;
    if (nameInput && nameInput !== tournamentStore.value?.name) {
      await renameTournament(nameInput).catch(console.error);
    }
  }

  function toggleTheme() {
    const next: 'dark' | 'light' = themeStore.value === 'dark' ? 'light' : 'dark';
    themeStore.value = next;
    localStorage.setItem('theme', next);
    emit('theme-changed', next).catch(() => {});
  }

  function setDesign(next: Design) {
    themeStore.design = next;
    localStorage.setItem('design', next);
    emit('design-changed', next).catch(() => {});
  }

  function toggleSnow() {
    themeStore.snow = !themeStore.snow;
    localStorage.setItem('snow', themeStore.snow ? 'on' : 'off');
    emit('snow-changed', themeStore.snow).catch(() => {});
  }
</script>

<header class="bar">
  <div class="left">
    {#if tournamentStore.value}
      {#if editingName}
        <input
          class="name-input"
          bind:value={nameInput}
          onblur={commitName}
          onkeydown={(e) => e.key === 'Enter' && commitName()}
          autofocus
        />
      {:else}
        <button class="name ghost" onclick={startEditName} title={tournamentStore.value.name}>
          {tournamentStore.value.name}
          {#if dirtyStore.value}<span class="dot" title="Unsaved changes">●</span>{/if}
        </button>
      {/if}
    {:else}
      <span class="app-name">Tournament Manager</span>
    {/if}
  </div>

  <nav class="actions">
    <select
      class="design-select"
      aria-label="Theme"
      value={themeStore.design}
      onchange={(e) => setDesign(e.currentTarget.value as Design)}
    >
      {#each Object.entries(designs) as [id, label] (id)}
        <option value={id}>{label}</option>
      {/each}
    </select>
    <button class="theme-btn" onclick={toggleTheme} title={themeStore.value === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}>
      {themeStore.value === 'dark' ? '☀' : '🌙'}
    </button>
    <button
      class="theme-btn snow-btn"
      onclick={toggleSnow}
      aria-pressed={themeStore.snow}
      aria-label="Snow on projector"
      title={themeStore.snow ? 'Turn off snow on projector' : 'Turn on snow on projector'}
    >❄</button>
    <button onclick={onNewTournament}>New</button>
    <button onclick={handleLoad}>Open…</button>
    {#if tournamentStore.value}
      <button onclick={handleSaveAs}>Save As…</button>
      <button onclick={handleClose} class="danger">Close</button>
      <button class="accent" onclick={openProjector}>Open Projector</button>
    {/if}
  </nav>
</header>

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.5rem 1.25rem;
    background: var(--bar-bg);
    border-bottom: 1px solid var(--border-soft);
    gap: 1rem;
    min-height: 3rem;
  }

  /* The name gives way first so the buttons stay on one row */
  .left { flex: 1 1 6rem; min-width: 0; }

  .app-name {
    font-weight: 600;
    font-size: 1rem;
    opacity: 0.8;
  }

  .name {
    font-weight: 600;
    font-size: 1rem;
    cursor: pointer;
    background: none;
    border: none;
    color: inherit;
    padding: 0.2rem 0.4rem;
    border-radius: 4px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name:hover { background: var(--bg-elevated); }

  .dot {
    color: var(--warn);
    margin-left: 0.3rem;
    font-size: 0.5rem;
    vertical-align: super;
  }

  .name-input {
    font-weight: 600;
    font-size: 1rem;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    color: inherit;
    padding: 0.2rem 0.5rem;
    max-width: 100%;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    align-items: center;
  }

  button {
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--btn-text);
    cursor: pointer;
    font-size: 0.875rem;
    padding: 0.35rem 0.85rem;
    transition: background 0.15s;
  }

  button:hover { background: var(--btn-hover); }
  button.ghost { background: transparent; border-color: transparent; }
  button.accent { background: var(--accent); border-color: var(--accent-hov); color: var(--on-accent); }
  button.accent:hover { background: var(--accent-hov); }
  button.danger { background: var(--danger-btn-bg); border-color: var(--danger-btn-line); color: var(--red); }

  .snow-btn[aria-pressed='true'] { background: var(--tab-active-bg); border-color: var(--live-line); color: var(--tab-active-text); }

  .design-select { padding-block: 0.35rem; font-size: 0.875rem; }

  .theme-btn {
    font-size: 1rem;
    padding: 0.3rem 0.6rem;
    line-height: 1;
  }
</style>
