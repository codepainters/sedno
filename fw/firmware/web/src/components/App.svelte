<script>
  import { app } from '../lib/app.svelte.js';
  import { atHome, goHome, router } from '../lib/router.svelte.js';
  import About from './About.svelte';
  import Drives from './Drives.svelte';
  import ErrorBar from './ErrorBar.svelte';
  import Header from './Header.svelte';
  import Images from './Images.svelte';
  import Setup from './Setup.svelte';

  // Before the first status, nothing but "connecting"; in WiFi Setup Mode,
  // only the setup form (and About).
  const view = $derived.by(() => {
    if (!app.status) {
      return 'loading';
    }
    if (app.status.wifi.setup && router.route.view !== 'about') {
      return 'setup';
    }
    return router.route.view;
  });
  const drive = $derived(router.route.drive);

  // A new view starts at the top of the page.
  $effect(() => {
    view;
    drive;
    window.scrollTo(0, 0);
    if (view === 'drives') {
      atHome();
    }
  });

  // Esc leaves the image selection and About; in a non-empty filter field it
  // clears the field instead.
  function onkeydown(e) {
    if (e.key !== 'Escape') {
      return;
    }
    if (view === 'images' && e.target.id === 'filter' && e.target.value) {
      return;
    }
    if (view === 'images' || view === 'about') {
      goHome();
    }
  }
</script>

<svelte:document {onkeydown} />

<Header {view} />
<ErrorBar />

<main>
  {#if view === 'loading'}
    <section id="view-loading">
      <p class="hint">Łączenie z Sedno…</p>
    </section>
  {:else if view === 'drives'}
    <Drives />
  {:else if view === 'images'}
    {#key drive}
      <Images {drive} />
    {/key}
  {:else if view === 'about'}
    <About />
  {:else if view === 'setup'}
    <Setup />
  {/if}
</main>

<style>
  main {
    max-width: 48rem;
    margin: 0 auto;
    padding: 1.25rem 1rem 3rem;
  }
  @media (max-width: 600px) {
    main {
      padding-top: 1rem;
    }
  }
</style>
