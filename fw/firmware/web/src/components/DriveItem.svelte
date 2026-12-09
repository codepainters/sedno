<script>
  import { api } from '../lib/api.js';
  import { refreshStatus, runCatchingError } from '../lib/app.svelte.js';
  import { navigate } from '../lib/router.svelte.js';
  import Icon from './Icon.svelte';

  let { drive, number, ready, active } = $props();

  const eject = () =>
    runCatchingError(async () => {
      await api('DELETE', `/api/drives/${number}`);
      await refreshStatus();
    });
</script>

<li class="drive">
  <div class="num" aria-label="Napęd {number}">
    {number}<span class={active ? 'led on' : 'led'} title={active ? 'Odczyt/zapis' : ''}></span>
  </div>

  {#if drive.image}
    <div class="info">
      <div class="name">
        <span class="fname" title={drive.image}>{drive.image}</span>
        <span
          class={drive.read_only ? 'badge ro' : 'badge'}
          title={drive.read_only ? 'Tylko do odczytu' : 'Odczyt i zapis'}>{drive.read_only ? 'R/O' : 'R/W'}</span>
      </div>
      {#if drive.description}
        <div class="desc" title={drive.description}>{drive.description}</div>
      {/if}
      {#if drive.last_track != null}
        <div class="meta">ścieżka {drive.last_track}</div>
      {/if}
    </div>
  {:else}
    <div class="info empty">PUSTY</div>
  {/if}

  <div class="actions">
    <button
      class="btn"
      title="Wybierz obraz"
      aria-label="Wybierz obraz dla napędu {number}"
      disabled={!ready}
      onclick={() => navigate(`#/drive/${number}`)}>
      <Icon name="disk" /><span class="label">Wybierz</span></button>
    {#if drive.image}
      <button class="btn" title="Wysuń" aria-label="Wysuń obraz z napędu {number}" onclick={eject}>
        <Icon name="eject" /><span class="label">Wysuń</span></button>
    {/if}
  </div>
</li>

<style>
  .drive {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.9rem 0;
    border-bottom: 1px solid var(--line);
  }
  .drive:first-child {
    border-top: 1px solid var(--line);
  }
  .num {
    position: relative;
    flex: none;
    width: 2.75rem;
    height: 2.75rem;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--navy);
    color: var(--cream);
    font-size: 1.4rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .led {
    position: absolute;
    right: -3px;
    top: -3px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 2px solid #fff;
    background: #c4cad4;
  }
  .led.on {
    background: var(--green);
    box-shadow: 0 0 6px var(--green);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .info.empty {
    color: #9aa3b2;
    font-weight: 600;
    letter-spacing: 0.08em;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }
  .fname {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .desc {
    color: var(--muted);
    font-size: 0.92rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    color: #98a1b0;
    font-size: 0.8rem;
  }
  .badge {
    flex: none;
    padding: 0 0.4rem;
    border-radius: 3px;
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    background: #e7ecf5;
    color: var(--navy);
  }
  .badge.ro {
    background: var(--amber-bg);
    color: var(--amber);
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    flex: none;
  }
  @media (max-width: 600px) {
    .drive {
      gap: 0.75rem;
    }
    .num {
      width: 2.4rem;
      height: 2.4rem;
      font-size: 1.2rem;
    }
    .actions .label {
      display: none;
    }
    .actions .btn {
      width: 44px;
      height: 44px;
      padding: 0;
    }
  }
</style>
