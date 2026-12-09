<script>
  import { api } from '../lib/api.js';
  import { app, refreshStatus, runCatchingError } from '../lib/app.svelte.js';
  import DriveItem from './DriveItem.svelte';
  import Icon from './Icon.svelte';

  const CARD_STATUS = {
    no_card: 'Brak karty SD – włóż kartę, aby wybrać obraz.',
    mounting: 'Trwa odczyt karty SD…',
    fault: 'Błąd karty SD – sprawdź kartę.',
  };

  const status = $derived(app.status);
  const ready = $derived(status.card === 'ready');
  // The LED is on for a drive accessed in the last 1.5 s.
  const active = $derived(
    status.drives.map(d => d.last_access_ms != null && status.uptime_ms - d.last_access_ms < 1500),
  );

  // Disabled while the request runs, so a double click doesn't reset twice.
  let resetting = $state(false);

  async function reset() {
    resetting = true;
    await runCatchingError(async () => {
      await api('POST', '/api/reset');
      await refreshStatus();
    });
    resetting = false;
  }
</script>

<section id="view-drives">
  <div class="view-head">
    <h2>Napędy</h2>
    <button
      class="btn"
      id="reset"
      title="Resetuj Meritum"
      aria-label="Resetuj Meritum"
      disabled={resetting}
      onclick={reset}>
      <Icon name="power" /><span class="label">Reset</span></button>
  </div>
  {#if !ready}
    <p class="notice" id="card-notice">{CARD_STATUS[status.card] ?? ''}</p>
  {/if}
  <ul class="drives" id="drives">
    {#each status.drives as drive, i (i)}
      <DriveItem {drive} number={i} {ready} active={active[i]} />
    {/each}
  </ul>
</section>

<style>
  .drives {
    list-style: none;
    margin: 0;
    padding: 0;
  }
</style>
