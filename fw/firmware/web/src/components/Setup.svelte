<script>
  import { api } from '../lib/api.js';
  import { app, runCatchingError, stopPolling } from '../lib/app.svelte.js';
  import Icon from './Icon.svelte';

  const wifi = app.status.wifi;
  let mode = $state(wifi.mode);
  let ssid = $state(wifi.ssid ?? '');
  let password = $state('');
  // null until the first scan.
  let networks = $state(null);
  let scanning = $state(false);
  let passwordInput = $state();

  // A scan lists every access point: one entry per name (the strongest), hidden
  // networks (no name) left out, strongest first.
  const found = $derived.by(() => {
    const best = new Map();
    for (const n of networks ?? []) {
      if (n.ssid && !(best.get(n.ssid)?.rssi >= n.rssi)) {
        best.set(n.ssid, n);
      }
    }
    return [...best.values()].sort((a, b) => b.rssi - a.rssi);
  });

  // Signal strength as 1-4 bars.
  const bars = rssi => (rssi >= -55 ? 4 : rssi >= -67 ? 3 : rssi >= -78 ? 2 : 1);

  function pick(network) {
    ssid = network.ssid;
    if (network.open) {
      password = '';
    } else {
      passwordInput.focus();
    }
  }

  const scan = () =>
    runCatchingError(async () => {
      scanning = true;
      try {
        networks = await api('GET', '/api/wifi/scan');
      } finally {
        scanning = false;
      }
    });

  const save = () =>
    runCatchingError(async () => {
      const config = mode === 'off' ? { mode } : { mode, ssid, password };
      await api('PUT', '/api/wifi', config);
      stopPolling();
      app.saved = {
        off: 'Zapisano. Sedno uruchamia się ponownie z wyłączonym WiFi.',
        access_point:
          `Zapisano. Sedno uruchamia się ponownie jako punkt dostępowy „${ssid}”. ` +
          'Połącz się z nim i otwórz http://192.168.4.1.',
        client:
          `Zapisano. Sedno uruchamia się ponownie jako klient sieci „${ssid}”. ` +
          'Znajdziesz je pod adresem http://sedno.local.',
      }[mode];
    });
</script>

<section id="view-setup">
  <div class="view-head"><h2>Konfiguracja WiFi</h2></div>
  {#if app.saved}
    <p id="setup-done">{app.saved}</p>
  {:else}
    <p class="notice" id="setup-intro">
      Tryb konfiguracji WiFi: emulacja napędów jest wstrzymana. Zapisanie ustawień uruchomi Sedno ponownie.
    </p>
    <div class="form" id="setup-form">
      <label
        >Tryb
        <select id="mode" bind:value={mode}>
          <option value="off">Wyłączone</option>
          <option value="access_point">Punkt dostępowy</option>
          <option value="client">Klient sieci</option>
        </select>
      </label>
      <div id="credentials" class="form" hidden={mode === 'off'}>
        <div class="row">
          <label
            ><span id="ssid-label">{mode === 'client' ? 'Sieć' : 'Nazwa'}</span>
            <input id="ssid" maxlength="32" autocomplete="off" bind:value={ssid} /></label>
          <button class="btn" id="scan" hidden={mode !== 'client'} disabled={scanning} onclick={scan}>
            {scanning ? 'Skanowanie…' : 'Skanuj'}</button>
        </div>
        {#if mode === 'client' && networks}
          {#if found.length}
            <ul class="networks">
              {#each found as network (network.ssid)}
                <li>
                  <button type="button" aria-pressed={network.ssid === ssid} onclick={() => pick(network)}>
                    <span class="ssid">{network.ssid}</span>
                    {#if !network.open}<Icon name="lock" />{/if}
                    <span class="bars" title="{network.rssi} dBm">
                      {#each [1, 2, 3, 4] as bar}<span class:on={bar <= bars(network.rssi)}></span>{/each}
                    </span>
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="hint">Nie znaleziono sieci.</p>
          {/if}
        {/if}
        <label
          >Hasło
          <input
            id="password"
            type="password"
            maxlength="63"
            autocomplete="new-password"
            bind:value={password}
            bind:this={passwordInput} />
        </label>
      </div>
      <p><button class="btn primary" id="save" onclick={save}>Zapisz i uruchom ponownie</button></p>
    </div>
  {/if}
</section>

<style>
  .form {
    display: grid;
    gap: 0.9rem;
    max-width: 26rem;
  }
  .form label {
    display: grid;
    gap: 0.25rem;
    font-size: 0.9rem;
    color: var(--muted);
  }
  .form input,
  .form select {
    height: 40px;
    padding: 0 0.65rem;
    font: inherit;
    color: var(--text);
    border: 1px solid #c9cfda;
    border-radius: 6px;
    background: #fff;
  }
  .form .row {
    display: flex;
    gap: 0.5rem;
    align-items: end;
  }
  .form .row label {
    flex: 1;
  }
  .networks {
    max-height: 15rem;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .networks li + li {
    border-top: 1px solid var(--line);
  }
  .networks button {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    width: 100%;
    padding: 0.55rem 0.65rem;
    font: inherit;
    color: var(--text);
    text-align: left;
    border: 0;
    background: #fff;
    cursor: pointer;
  }
  .networks button:hover {
    background: var(--soft);
  }
  .networks button:focus-visible {
    outline: 2px solid var(--navy);
    outline-offset: -2px;
  }
  .networks button[aria-pressed='true'] {
    background: var(--soft);
    box-shadow: inset 3px 0 var(--navy);
    font-weight: 600;
  }
  .ssid {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .networks :global(.ic) {
    width: 16px;
    height: 16px;
    color: var(--muted);
  }
  .bars {
    display: flex;
    gap: 2px;
    align-items: end;
    height: 14px;
  }
  .bars span {
    width: 4px;
    border-radius: 1px;
    background: var(--line);
  }
  .bars span:nth-child(1) {
    height: 25%;
  }
  .bars span:nth-child(2) {
    height: 50%;
  }
  .bars span:nth-child(3) {
    height: 75%;
  }
  .bars span:nth-child(4) {
    height: 100%;
  }
  .bars span.on {
    background: var(--navy);
  }
</style>
