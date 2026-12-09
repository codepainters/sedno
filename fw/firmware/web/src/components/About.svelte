<script>
  import { app } from '../lib/app.svelte.js';
  import { GITHUB_URL } from '../lib/config.js';
  import { goHome } from '../lib/router.svelte.js';

  const status = $derived(app.status);

  const CARD = { ready: 'gotowa', no_card: 'brak', mounting: 'odczyt…', fault: 'błąd' };

  function formatUptime(ms) {
    const m = Math.floor(ms / 60000),
      h = Math.floor(m / 60),
      d = Math.floor(h / 24);
    if (d) return `${d} d ${h % 24} h`;
    if (h) return `${h} h ${m % 60} min`;
    return `${m} min`;
  }

  function describeWifi(w) {
    switch (w.mode) {
      case 'access_point':
        return `Punkt dostępowy „${w.ssid}”.`;
      case 'client':
        return (
          `Klient sieci „${w.ssid}”` +
          (w.setup ? '.' : w.connected ? `, połączono, adres ${w.ip}.` : ', brak połączenia.')
        );
      default:
        return 'Wyłączone.';
    }
  }
</script>

<section id="view-about">
  <div class="view-head"><h2>Projekt Sedno</h2></div>
  <div id="about-text">
    <p>Emulator napędów dyskietek dla komputera Meritum.</p>
    <p>Autor: <a href="mailto:pwegrzyn@codepainters.com">Przemysław "Czajnik" Węgrzyn</a>.</p>
    <p>
      Projekt powstał na bazie dostępnej w Internecie dokumentacji, w szczególności dokumentu "Dokumentacja
      Techniczno-Ruchowa, Stacja Dysków Elastycznych Meritum", oraz wielu eksperymentów. Więcej informacji (także
      technicznych) na <a href="https://codepainters.com/sedno/" target="_blank">stronie projektu</a>.
    </p>
    <p>Podziękowania: kris3d, Darek&nbsp;Majchrzak, Daniel&nbsp;Tomczyk, Krzysztof&nbsp;Odachowski, Miksol i Damik!</p>
  </div>
  <dl class="facts">
    <dt>Firmware</dt>
    <dd id="about-version">{status.version}</dd>
    <dt>Czas pracy</dt>
    <dd id="about-uptime">{formatUptime(status.uptime_ms)}</dd>
    <dt>Karta SD</dt>
    <dd id="about-card">{status.wifi.setup ? '—' : (CARD[status.card] ?? status.card)}</dd>
    <dt>Repo</dt>
    <dd><a id="about-github" href={GITHUB_URL} target="_blank" rel="noopener">GitHub</a></dd>
  </dl>
  <h3>WiFi</h3>
  <p id="about-wifi">{describeWifi(status.wifi)}</p>
  {#if !status.wifi.setup}
    <p class="hint" id="wifi-hint">
      Aby zmienić ustawienia WiFi, przytrzymaj przycisk przez 5 sekund. Sedno uruchomi się ponownie w trybie
      konfiguracji WiFi, z wstrzymaną emulacją napędów.
    </p>
  {/if}
  <p><button class="btn" id="about-back" onclick={goHome}>Powrót</button></p>
</section>

<style>
  dl.facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.3rem 1.5rem;
    margin: 1rem 0;
  }
  dl.facts dt {
    color: var(--muted);
  }
  dl.facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
