<script lang="ts">
  import { onMount } from 'svelte';
  import { tournamentStore } from '$lib/stores/tournament.svelte';
  import GroupPhaseView from '$lib/components/projector/GroupPhaseView.svelte';
  import PlayoffsView from '$lib/components/projector/PlayoffsView.svelte';
  import ResultsView from '$lib/components/projector/ResultsView.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { toggleFullscreenProjector } from '$lib/ipc/commands';

  const t = $derived(tournamentStore.value);
  const phase = $derived(t?.phase);

  let scale = $state(1.0);

  // Six arms, each with one pair of barbs and a small inner hexagon
  const FLAKE = [0, 60, 120, 180, 240, 300].map((deg) => {
    const p = (r: number, off = 0) => {
      const a = ((deg + off) * Math.PI) / 180;
      return `${(12 + r * Math.sin(a)).toFixed(2)} ${(12 - r * Math.cos(a)).toFixed(2)}`;
    };
    return `M12 12L${p(11)}M${p(9.5, -18)}L${p(6.5)}L${p(9.5, 18)}M${p(3)}L${p(3, 60)}`;
  }).join('');

  // Random everywhere; one flake per column so they don't clump. Negative delays start them mid-fall.
  const FLAKES = 12;
  const flakes = Array.from({ length: FLAKES }, (_, i) => {
    const duration = 34 + Math.random() * 22;
    return {
      left: ((i + Math.random()) / FLAKES) * 100,
      size: 22 + Math.random() * 16,
      duration,
      delay: Math.random() * duration,
      sway: 0.75 + Math.random(),
      swayDuration: 5 + Math.random() * 4,
    };
  });

  onMount(() => {
    const saved = localStorage.getItem('projector-scale');
    if (saved) scale = Math.max(0.4, Math.min(2.0, parseFloat(saved) || 1.0));
  });

  function changeScale(delta: number) {
    scale = parseFloat(Math.max(0.4, Math.min(2.0, scale + delta)).toFixed(1));
    localStorage.setItem('projector-scale', String(scale));
  }

  function handleKey(e: KeyboardEvent) {
    if (e.key === 'F11') {
      e.preventDefault();
      toggleFullscreenProjector().catch(() => {});
    }
  }

  const scaleW = $derived((100 / scale).toFixed(2) + '%');
  const scaleH = $derived(`calc((100vh - var(--band-h)) / ${scale})`);
</script>

<svelte:window onkeydown={handleKey} />

<div class="projector">
  <!-- Decorative strip; zero height unless the theme defines one -->
  <div class="band art" aria-hidden="true"></div>

  <!-- Scaled content -->
  <div class="content-wrap" style="transform: scale({scale}); transform-origin: top left; width: {scaleW}; height: {scaleH};">
    {#if !t || phase === 'setup'}
      <div class="idle">
        {#if themeStore.design === 'default'}
          <div class="logo">🏆</div>
        {:else}
          <div class="emblem art" aria-hidden="true"></div>
        {/if}
        <p>Waiting for tournament…</p>
      </div>

    {:else if phase === 'group'}
      <GroupPhaseView />

    {:else if phase === 'playoffs' && t.playoffs}
      <PlayoffsView />

    {:else if phase === 'finished'}
      <ResultsView />
    {/if}
  </div>

  {#if themeStore.snow}
    <div class="snow" aria-hidden="true"><div class="gust">
      {#each flakes as f}
        <svg
          viewBox="0 0 24 24"
          width={f.size}
          height={f.size}
          style="left: {f.left}%; --sway: {f.sway}rem; animation-duration: {f.duration}s, {f.swayDuration}s; animation-delay: -{f.delay}s"
        ><path d={FLAKE} /></svg>
      {/each}
    </div></div>
  {/if}

  <!-- Scale controls (not scaled) -->
  <div class="scale-controls">
    <button onclick={() => changeScale(-0.1)} title="Zoom out" disabled={scale <= 0.4}>−</button>
    <span class="scale-val">{Math.round(scale * 100)}%</span>
    <button onclick={() => changeScale(0.1)} title="Zoom in" disabled={scale >= 2.0}>+</button>
  </div>

  <div class="hint">Press F11 to toggle fullscreen</div>
</div>

<style>
  .projector {
    position: relative;
    height: 100vh;
    overflow: hidden;
  }

  .content-wrap {
    /* dimensions are set inline; transform-origin: top left in inline style */
  }

  .idle {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    height: 100%;
    gap: 1rem;
    text-align: center;
  }

  .logo { font-size: 5rem; }

  /* Theme artwork: single-colour SVG masks, tinted by the theme. `glow` is an optional second layer. */
  .art { position: relative; }
  .art::before, .art::after { content: ''; position: absolute; inset: 0; }
  .art::before { background: var(--art-ink); mask: var(--art) var(--art-fit); }
  .art::after  { background: var(--art-glow-ink); mask: var(--art-glow) var(--art-fit); }

  .band {
    --art: var(--band-art);
    --art-glow: var(--band-glow);
    --art-ink: var(--band-ink);
    --art-fit: left center / auto 100% repeat-x;
    height: var(--band-h);
    background: var(--band-bg);
  }

  .emblem {
    --art: var(--emblem-art);
    --art-glow: var(--emblem-glow);
    --art-ink: var(--emblem-ink);
    --art-fit: center / contain no-repeat;
    width: 30rem;
    max-width: 70vw;
    height: 18rem;
  }

  .idle p {
    opacity: 0.3;
    font-size: 1.5rem;
  }

  /* Snow: a few small flakes, moved by transform only. Translucency is in the stroke colour,
     because opacity on the full-screen parent would re-blend the whole view every frame. */
  .snow {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    color: color-mix(in srgb, var(--snow) 60%, transparent);
    z-index: 50;
  }

  .snow svg {
    position: absolute;
    top: -3rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
    stroke-linecap: round;
    animation: snowfall linear infinite, sway ease-in-out infinite alternate;
    will-change: transform, translate;
  }

  /* Moves every flake together: a quick push, then a slow settle */
  .gust {
    position: absolute;
    inset: 0;
    animation: gust 26s ease-in-out infinite;
  }

  @keyframes snowfall {
    to { transform: translate3d(0, 108vh, 0) rotate(160deg); }
  }

  @keyframes sway {
    from { translate: calc(-1 * var(--sway)) 0; }
    to   { translate: var(--sway) 0; }
  }

  @keyframes gust {
    0%, 30%   { transform: translate3d(0, 0, 0); }
    42%       { transform: translate3d(9rem, 0, 0); }
    50%       { transform: translate3d(7.5rem, 0, 0); }
    58%       { transform: translate3d(10rem, 0, 0); }
    100%      { transform: translate3d(0, 0, 0); }
  }

  @media (prefers-reduced-motion: reduce) {
    .snow svg, .gust { animation-play-state: paused; }
  }

  /* Scale controls */
  .scale-controls {
    position: fixed;
    bottom: 0.75rem;
    left: 1rem;
    display: flex;
    align-items: center;
    gap: 0.3rem;
    opacity: 0.15;
    transition: opacity 0.2s;
    z-index: 100;
  }

  .scale-controls:hover { opacity: 1; }

  .scale-controls button {
    background: var(--p-control);
    border: 1px solid var(--border-soft);
    border-radius: 4px;
    color: var(--btn-text);
    cursor: pointer;
    font-size: 1rem;
    font-weight: 700;
    line-height: 1;
    padding: 0.15rem 0.55rem;
    transition: background 0.12s;
  }

  .scale-controls button:hover:not(:disabled) { background: var(--bg-elevated); }
  .scale-controls button:disabled { opacity: 0.3; cursor: not-allowed; }

  .scale-val {
    font-size: 0.7rem;
    color: var(--btn-text);
    min-width: 2.75rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .hint {
    position: fixed;
    bottom: 0.75rem;
    right: 1rem;
    font-size: 0.7rem;
    opacity: 0.15;
  }
</style>
