<script lang="ts">
  import {
    cancelPlayoffMatch,
    pauseMatchTimer,
    resumeMatchTimer,
    setMatchTimeLimit,
    startPlayoffMatch,
    submitPlayoffResult,
  } from '$lib/ipc/commands';
  import { tournamentStore } from '$lib/stores/tournament.svelte';
  import type { Match } from '$lib/ipc/types';
  import ResultDialog from './ResultDialog.svelte';

  let { match }: { match: Match } = $props();

  const t = $derived(tournamentStore.value!);
  const teamA = $derived(t.teams.find((x) => x.id === match.teamA)?.name ?? match.teamA);
  const teamB = $derived(t.teams.find((x) => x.id === match.teamB)?.name ?? match.teamB);
  const isPaused = $derived(match.pausedAt != null);
  const hasBothTeams = $derived(!!match.teamA && !!match.teamB);

  const timeLimitSec = $derived(() => {
    if (match.timeLimitSeconds != null) return match.timeLimitSeconds;
    const mins = t.config.defaultMatchMinutes;
    return mins > 0 ? mins * 60 : 0;
  });

  let elapsedSec = $state(0);

  $effect(() => {
    if (match.status !== 'inProgress' || !match.startedAt) {
      elapsedSec = 0;
      return;
    }
    const compute = () => {
      const startMs = new Date(match.startedAt!).getTime();
      const pausedElapsed = match.pausedElapsedSeconds ?? 0;
      if (match.pausedAt) {
        const pausedMs = new Date(match.pausedAt).getTime();
        elapsedSec = Math.floor((pausedMs - startMs) / 1000) - pausedElapsed;
      } else {
        elapsedSec = Math.floor((Date.now() - startMs) / 1000) - pausedElapsed;
      }
    };
    compute();
    if (!match.pausedAt) {
      const id = setInterval(compute, 1000);
      return () => clearInterval(id);
    }
  });

  const remainingSec = $derived(() => {
    const lim = timeLimitSec();
    if (lim <= 0) return null;
    return lim - elapsedSec;
  });

  function formatTime(sec: number): string {
    const abs = Math.abs(sec);
    const m = Math.floor(abs / 60).toString().padStart(2, '0');
    const s = (abs % 60).toString().padStart(2, '0');
    return `${sec < 0 ? '+' : ''}${m}:${s}`;
  }

  const timerClass = $derived(() => {
    const r = remainingSec();
    if (r == null) return '';
    if (r < 0) return 'overtime';
    if (r < 60) return 'urgent';
    if (r < 120) return 'warning';
    return 'ok';
  });

  let showDialog = $state(false);
  let editingTimeLimit = $state(false);
  let timeLimitInput = $state('');

  const winner = $derived(() => {
    if (match.status !== 'completed') return null;
    if (match.cupsA > match.cupsB) return match.teamA;
    if (match.cupsB > match.cupsA) return match.teamB;
    return null;
  });

  const statusLabel: Record<string, string> = {
    scheduled: 'Scheduled',
    inProgress: 'Playing',
    completed: 'Done',
  };

  async function handleStart() {
    await startPlayoffMatch(match.id).catch((e) => alert(e));
  }

  async function handleCancel() {
    await cancelPlayoffMatch(match.id).catch((e) => alert(e));
  }

  async function handleSubmit(cupsA: number, cupsB: number) {
    await submitPlayoffResult(match.id, cupsA, cupsB);
  }

  async function handlePauseResume() {
    if (isPaused) {
      await resumeMatchTimer(match.id).catch((e) => alert(e));
    } else {
      await pauseMatchTimer(match.id).catch((e) => alert(e));
    }
  }

  function startEditTimeLimit() {
    const lim = timeLimitSec();
    timeLimitInput = lim > 0 ? String(Math.floor(lim / 60)) : '';
    editingTimeLimit = true;
  }

  async function commitTimeLimit() {
    editingTimeLimit = false;
    const mins = parseInt(timeLimitInput, 10);
    const secs = isNaN(mins) || mins <= 0 ? null : mins * 60;
    await setMatchTimeLimit(match.id, secs).catch((e) => alert(e));
  }
</script>

<div
  class="card"
  class:in-progress={match.status === 'inProgress'}
  class:completed={match.status === 'completed'}
  class:pending={!hasBothTeams}
>
  <div class="header">
    <span class="status {match.status}">{statusLabel[match.status] ?? match.status}</span>
  </div>

  <div class="matchup">
    <span class="team" class:winner={winner() === match.teamA}>{hasBothTeams ? teamA : '?'}</span>
    <div class="score">
      {#if match.status === 'completed'}
        <span class="cups" class:win={winner() === match.teamA}>{match.cupsA}</span>
        <span class="dash">–</span>
        <span class="cups" class:win={winner() === match.teamB}>{match.cupsB}</span>
      {:else}
        <span class="dash">vs</span>
      {/if}
    </div>
    <span class="team right" class:winner={winner() === match.teamB}>{hasBothTeams ? teamB : '?'}</span>
  </div>

  {#if match.status === 'inProgress'}
    <div class="timer-row">
      {#if timeLimitSec() > 0}
        <span class="timer {timerClass()}">
          {#if (remainingSec() ?? 1) < 0}⏱ +{formatTime(elapsedSec - timeLimitSec())}
          {:else}⏱ {formatTime(remainingSec()!)}
          {/if}
        </span>
      {:else}
        <span class="timer ok">⏱ {formatTime(elapsedSec)}</span>
      {/if}

      <button class="icon-btn" onclick={handlePauseResume} title={isPaused ? 'Resume' : 'Pause'}>
        {isPaused ? '▶' : '⏸'}
      </button>

      {#if editingTimeLimit}
        <input
          type="number"
          class="time-input"
          bind:value={timeLimitInput}
          placeholder="min"
          min="1"
          max="120"
          onblur={commitTimeLimit}
          onkeydown={(e) => e.key === 'Enter' && commitTimeLimit()}
          autofocus
        />
      {:else}
        <button class="icon-btn muted" onclick={startEditTimeLimit} title="Set time limit">
          {timeLimitSec() > 0 ? `${Math.floor(timeLimitSec() / 60)}min` : 'set limit'}
        </button>
      {/if}
    </div>
  {/if}

  <div class="actions">
    {#if !hasBothTeams}
      <span class="tbd">Waiting for teams</span>
    {:else if match.status === 'scheduled'}
      <button class="small primary" onclick={handleStart}>Start</button>
    {:else if match.status === 'inProgress'}
      <button class="small" onclick={handleCancel}>Cancel</button>
      <button class="small primary" onclick={() => { showDialog = true; }}>Submit result</button>
    {/if}
  </div>
</div>

{#if showDialog}
  <ResultDialog
    {match}
    tournament={t}
    onSubmit={handleSubmit}
    onClose={() => { showDialog = false; }}
  />
{/if}

<style>
  .card {
    background: var(--bg-raised);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0.75rem 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    transition: border-color 0.15s;
    min-height: 9.5rem;
  }

  .card.in-progress { border-color: var(--live-line); background: var(--live-bg); }
  .card.completed   { border-color: var(--done-line); background: var(--done-bg); }
  .card.pending     { opacity: 0.5; }

  .header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .status {
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding: 0.12rem 0.45rem;
    border-radius: 4px;
  }

  .status.scheduled  { background: var(--bg-elevated); color: var(--text-dim); }
  .status.inProgress { background: var(--info-bg); color: var(--info-text); }
  .status.completed  { background: var(--ok-bg); color: var(--ok-text); }

  .matchup {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .team {
    flex: 1;
    font-size: 0.95rem;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .team.right  { text-align: right; }
  .team.winner { color: var(--win); }

  .score {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 1.05rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  .cups { color: var(--text-primary); }
  .cups.win { color: var(--win); }
  .dash { opacity: 0.35; font-weight: 400; font-size: 0.85rem; }

  .timer-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding-top: 0.1rem;
  }

  .timer {
    font-variant-numeric: tabular-nums;
    font-size: 0.9rem;
    font-weight: 700;
    flex: 1;
  }

  .timer.ok      { color: var(--green); }
  .timer.warning { color: var(--yellow); }
  .timer.urgent  { color: var(--orange); }
  .timer.overtime{ color: var(--red); }

  .icon-btn {
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 5px;
    color: var(--text-primary);
    cursor: pointer;
    font-size: 0.8rem;
    padding: 0.2rem 0.5rem;
    flex-shrink: 0;
  }

  .icon-btn.muted { color: var(--text-muted); font-size: 0.72rem; }
  .icon-btn:hover { background: var(--btn-hover); }

  .time-input {
    background: var(--bg-input);
    border: 1px solid var(--border-focus);
    border-radius: 5px;
    color: var(--text-primary);
    font-size: 0.78rem;
    padding: 0.15rem 0.4rem;
    width: 4rem;
  }

  .actions {
    display: flex;
    gap: 0.4rem;
    justify-content: flex-end;
    align-items: center;
    margin-top: auto;
  }

  .tbd {
    font-size: 0.75rem;
    color: var(--text-faint);
    font-style: italic;
  }

  button.small {
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 5px;
    color: var(--text-primary);
    cursor: pointer;
    font-size: 0.78rem;
    padding: 0.25rem 0.7rem;
  }

  button.small:disabled { opacity: 0.35; cursor: not-allowed; }
  button.small.primary { background: var(--accent); border-color: var(--accent-hov); color: var(--on-accent); }
  button.small.primary:hover:not(:disabled) { background: var(--accent-hov); }
</style>
