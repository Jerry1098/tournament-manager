<script lang="ts">
  import { addTeam, removeTeam, renameTeam, setTeamPlayTime } from '$lib/ipc/commands';
  import type { PlayTime, Team } from '$lib/ipc/types';
  import { tournamentStore } from '$lib/stores/tournament.svelte';

  let newName = $state('');
  let editingId = $state<string | null>(null);
  let editName = $state('');

  const teams = $derived(tournamentStore.value?.teams ?? []);
  const isSetup = $derived(tournamentStore.value?.phase === 'setup');

  async function handleAdd() {
    if (!newName.trim()) return;
    try {
      await addTeam(newName.trim());
      newName = '';
    } catch (e) {
      alert(e);
    }
  }

  async function handlePlayTime(select: HTMLSelectElement, team: Team) {
    await setTeamPlayTime(team.id, select.value as PlayTime).catch((e) => {
      select.value = team.playTime; // not saved: show the stored value again
      alert(e);
    });
  }

  async function startEdit(id: string, name: string) {
    editingId = id;
    editName = name;
  }

  async function commitEdit() {
    if (editingId && editName.trim()) {
      await renameTeam(editingId, editName.trim()).catch((e) => alert(e));
    }
    editingId = null;
  }
</script>

<section class="team-list">
  <h3>Teams <span class="count">{teams.length}</span></h3>

  {#if isSetup}
    <form class="add-row" onsubmit={(e) => { e.preventDefault(); handleAdd(); }}>
      <input bind:value={newName} placeholder="Team name…" />
      <button type="submit" disabled={!newName.trim()}>Add</button>
    </form>
  {/if}

  <ul>
    {#each teams as team (team.id)}
      <li>
        {#if editingId === team.id}
          <input
            class="edit-input"
            bind:value={editName}
            onblur={commitEdit}
            onkeydown={(e) => e.key === 'Enter' && commitEdit()}
            autofocus
          />
        {:else}
          <span class="team-name">{team.name}</span>
        {/if}

        {#if isSetup}
          <div class="actions">
            <select
              class:preferred={team.playTime !== 'normal'}
              value={team.playTime}
              aria-label="When {team.name} should play"
              title="When this team's group matches should be scheduled"
              onchange={(e) => handlePlayTime(e.currentTarget, team)}
            >
              <option value="early">Early</option>
              <option value="normal">Normal</option>
              <option value="late">Late</option>
            </select>
            <button class="icon" onclick={() => startEdit(team.id, team.name)}>✎</button>
            <button class="icon danger" onclick={() => removeTeam(team.id).catch((e) => alert(e))}>✕</button>
          </div>
        {/if}
      </li>
    {/each}

    {#if teams.length === 0}
      <li class="empty">No teams yet.</li>
    {/if}
  </ul>
</section>

<style>
  .team-list {
    min-width: 14rem;
  }

  h3 {
    margin: 0 0 0.75rem;
    font-size: 0.9rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    opacity: 0.6;
  }

  .count {
    background: var(--bg-elevated);
    border-radius: 10px;
    font-size: 0.75rem;
    padding: 0 0.4rem;
  }

  .add-row {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }

  .add-row input { flex: 1; }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: var(--bg-elevated);
    border-radius: 6px;
    padding: 0.45rem 0.75rem;
    gap: 0.5rem;
  }

  li.empty {
    opacity: 0.4;
    font-size: 0.875rem;
    justify-content: center;
    background: transparent;
  }

  .team-name { flex: 1; font-size: 0.95rem; }

  .edit-input {
    flex: 1;
    background: var(--bg-sunken);
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    color: var(--btn-text);
    font-size: 0.95rem;
    padding: 0.15rem 0.4rem;
  }

  .actions { display: flex; gap: 0.25rem; }

  input {
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--btn-text);
    font-size: 0.875rem;
    padding: 0.4rem 0.65rem;
  }

  select {
    background-color: var(--bg-sunken); /* not the shorthand: keeps the global arrow */
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text-muted);
    font-size: 0.8rem;
    padding: 0.2rem 1.6rem 0.2rem 0.3rem;
  }

  select.preferred {
    border-color: var(--border-strong);
    color: var(--btn-text);
    font-weight: 600;
  }

  button {
    background: var(--btn-raised);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--btn-text);
    cursor: pointer;
    font-size: 0.8rem;
    padding: 0.3rem 0.7rem;
  }

  button.icon { padding: 0.25rem 0.5rem; }
  button.danger { color: var(--red); }
  button:disabled { opacity: 0.4; cursor: not-allowed; }
</style>
