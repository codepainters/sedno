<script>
  import { app } from '../lib/app.svelte.js';
  import { GITHUB_URL, MAIL_URL } from '../lib/config.js';
  import { goHome, navigate, router } from '../lib/router.svelte.js';
  import Icon from './Icon.svelte';

  let { view } = $props();

  const CARD_STATUS = {
    no_card: 'BRAK KARTY',
    mounting: 'ODCZYT KARTY…',
    fault: 'BŁĄD KARTY',
  };

  const status = $derived(app.status);
  const badge = $derived(status && !status.wifi.setup ? CARD_STATUS[status.card] : null);

  function home(e) {
    e.preventDefault();
    if (router.route.view !== 'drives') {
      goHome();
    }
  }

  function about(e) {
    e.preventDefault();
    if (router.route.view !== 'about') {
      navigate('#/about');
    }
  }
</script>

<header class="top">
  <a class="logo" id="logo" href="#/" onclick={home}>
    <img src="logo.png" alt="Sedno" width="733" height="212" />
  </a>
  <p class="version">
    <span id="version">Firmware {status?.version ?? '…'}</span>
    {#if badge}<span class="card-badge" id="card-badge">{badge}</span>{/if}
  </p>
  <nav class="links">
    <a id="github" href={GITHUB_URL} target="_blank" rel="noopener" title="GitHub" aria-label="GitHub">
      <Icon name="github" solid />
    </a>
    <a id="mail" href={MAIL_URL} title="E-mail" aria-label="E-mail"> <Icon name="mail" /></a>
    <a
      id="about-link"
      href="#/about"
      title="Informacje"
      aria-label="Informacje"
      aria-current={view === 'about' ? 'page' : undefined}
      onclick={about}>
      <Icon name="info" />
    </a>
  </nav>
</header>

<style>
  .top {
    background: var(--navy-dark) url(bg.jpg) repeat center top;
    background-size: 960px auto;
    color: var(--cream);
    text-align: center;
    padding: 1.5rem 1rem 1rem;
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.25);
  }
  .logo {
    display: inline-block;
    line-height: 0;
    border-radius: 4px;
  }
  .logo img {
    width: 260px;
    max-width: 60vw;
    height: auto;
  }
  .version {
    margin: 0.6rem 0 0;
    font-size: 0.9rem;
    letter-spacing: 0.03em;
    opacity: 0.9;
  }
  .card-badge {
    display: inline-block;
    margin-left: 0.5rem;
    padding: 0 0.45rem;
    border-radius: 3px;
    background: #d84b3a;
    color: #fff;
    font-size: 0.75rem;
    font-weight: 600;
    letter-spacing: 0.05em;
    vertical-align: 1px;
  }
  .links {
    display: flex;
    justify-content: center;
    gap: 0.4rem;
    margin-top: 0.6rem;
  }
  .links a {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    color: var(--cream);
    opacity: 0.85;
  }
  .links a:hover,
  .links a:focus-visible {
    opacity: 1;
    background: rgb(247 242 220 / 0.14);
    outline: none;
  }
  .links a[aria-current='page'] {
    opacity: 1;
    background: rgb(247 242 220 / 0.2);
  }
  .links :global(.ic) {
    width: 22px;
    height: 22px;
  }
</style>
