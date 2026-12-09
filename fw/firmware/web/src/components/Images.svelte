<script>
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { app, refreshStatus, runCatchingError } from '../lib/app.svelte.js';
  import { goHome } from '../lib/router.svelte.js';
  import Icon from './Icon.svelte';

  // The drive to choose an image for. App re-creates this component per drive.
  let { drive } = $props();

  let list = $state(null); // the /api/images reply; null while loading
  let query = $state('');
  let busy = $state(false); // a mount is in progress
  let filter = $state();

  // Lowercase, without Polish diacritics, for the filter.
  const normalizeStr = s => s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replace(/ł/g, 'l');

  const rows = $derived(
    (list?.images ?? []).map(img => ({ img, search: normalizeStr(`${img.name} ${img.description ?? ''}`) })),
  );
  const normalizedQuery = $derived(normalizeStr(query.trim()));
  const matches = row => normalizedQuery === '' || row.search.includes(normalizedQuery);
  const shown = $derived(rows.filter(matches).length);

  // Map: image name (compared case-insensitively, as the firmware does) → the
  // drives holding it.
  const where = $derived.by(() => {
    const map = new Map();
    app.status.drives.forEach((d, i) => {
      if (!d.image) return;
      const name = d.image.toUpperCase();
      if (!map.has(name)) map.set(name, []);
      map.get(name).push({ drive: i, readOnly: d.read_only });
    });
    return map;
  });

  // An image can be in several drives only if all of them have it read-only.
  function usage(img) {
    // drives with image in question mounted
    const mounts = where.get(img.name.toUpperCase()) ?? [];
    // ...but excluding drive we select the image for
    const others = mounts.filter(m => m.drive !== drive);
    // ...others in R/W mode
    const writers = others.filter(m => !m.readOnly);

    const drives = ms => ms.map(m => m.drive).join(', ');
    return {
      here: mounts.some(m => m.drive === drive),
      // R/W mount is exclusive
      blockedRW: others.length > 0,
      // R/O mount is blocked by any R/W mount
      blockedRO: writers.length > 0,
      others: drives(others),
      writers: drives(writers),
      tag: others.length === 0 ? null : `w napędzie ${drives(others)}` + (writers.length === 0 ? ' (R/O)' : ''),
    };
  }

  async function load() {
    list = null;
    let reply = null;
    await runCatchingError(async () => {
      reply = await api('GET', '/api/images');
    });
    list = reply ?? { images: [], truncated: false, failed: true };
  }

  async function mountImage(image, readOnly) {
    busy = true;
    const ok = await runCatchingError(async () => {
      await api('PUT', `/api/drives/${drive}`, { image, read_only: readOnly });
      await refreshStatus();
    });
    busy = false;
    if (ok) goHome();
  }

  onMount(() => {
    // only focus filter input on desktop browsers
    if (matchMedia('(hover: hover) and (pointer: fine)').matches) {
      filter.focus();
    }
    load();
  });
</script>

<section id="view-images">
  <div class="view-head">
    <button class="btn icon-only" id="images-back" title="Anuluj (Esc)" aria-label="Anuluj" onclick={goHome}>
      <Icon name="back" />
    </button>
    <h2 id="images-title">Napęd {drive} – wybór obrazu</h2>
  </div>

  <div class="toolbar">
    <label class="search">
      <Icon name="search" />
      <input
        id="filter"
        type="search"
        placeholder="Szukaj…"
        aria-label="Szukaj obrazu"
        autocomplete="off"
        bind:value={query}
        bind:this={filter} />
    </label>
    <button class="btn icon-only" id="images-refresh" title="Odśwież listę" aria-label="Odśwież listę" onclick={load}>
      <Icon name="refresh" />
    </button>
  </div>

  <p class="notice" id="truncated" hidden={!list?.truncated}>Lista niepełna – za dużo obrazów na karcie.</p>

  <table class="images">
    <thead>
      <tr>
        <th class="c-name">Nazwa</th><th class="c-desc">Opis</th>
        <th class="c-act">Montuj</th>
      </tr>
    </thead>
    <tbody id="images" class:busy>
      {#each rows as row (row.img.name)}
        {@const img = row.img}
        {@const u = usage(img)}
        <tr class={u.here ? 'current' : u.blockedRO ? 'used' : ''} hidden={!matches(row)}>
          <td class="c-name">
            <span class="fname" title={img.name}>{img.name}</span>
            {#if u.here}<span class="tag">w tym napędzie</span>{/if}
            {#if u.tag}<span class="tag">{u.tag}</span>{/if}</td>
          <td class="c-desc">{img.description ?? ''}</td>
          <td class="c-act">
            <div class="pair">
              <button
                class="btn primary"
                disabled={u.blockedRW}
                onclick={() => mountImage(img.name, false)}
                title={u.blockedRW ? `Obraz jest w napędzie ${u.others}` : 'Odczyt i zapis'}>
                R/W
              </button>
              <button
                class="btn"
                disabled={u.blockedRO}
                onclick={() => mountImage(img.name, true)}
                title={u.blockedRO ? `Obraz jest w napędzie ${u.writers} (R/W)` : 'Tylko do odczytu'}>
                R/O
              </button>
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  <p class="empty-list" id="images-status" hidden={list && shown > 0}>
    {!list
      ? 'Wczytywanie…'
      : list.failed
        ? 'Nie udało się wczytać listy obrazów.'
        : list.images.length === 0
          ? 'BRAK OBRAZÓW'
          : 'Brak obrazów pasujących do wyszukiwania.'}
  </p>

  <p><button class="btn" id="images-cancel" onclick={goHome}>Anuluj</button></p>
</section>

<style>
  .toolbar {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }
  .search {
    position: relative;
    flex: 1;
  }
  .search :global(.ic) {
    position: absolute;
    left: 0.7rem;
    top: 50%;
    translate: 0 -50%;
    color: #98a1b0;
    pointer-events: none;
  }
  .search input {
    width: 100%;
    height: 40px;
    padding: 0 0.75rem 0 2.3rem;
    font: inherit;
    border: 1px solid #c9cfda;
    border-radius: 6px;
  }
  table.images {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .images th {
    text-align: left;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    padding: 0.4rem 0.5rem;
    border-bottom: 2px solid var(--line);
  }
  .images td {
    padding: 0.55rem 0.5rem;
    border-bottom: 1px solid var(--line);
    vertical-align: middle;
  }
  .images .c-name {
    width: 38%;
  }
  .images .c-act {
    width: 8.5rem;
    text-align: right;
  }
  .images td.c-name {
    overflow: hidden;
  }
  .images td.c-desc {
    color: var(--muted);
    font-size: 0.92rem;
    overflow-wrap: anywhere;
  }
  .fname {
    display: block;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    display: inline-block;
    font-size: 0.75rem;
    color: var(--amber);
    font-weight: 600;
  }
  .images tr.current td {
    background: #f0f4fb;
  }
  .images tr.current .tag {
    color: var(--navy);
  }
  .tag + .tag {
    margin-left: 0.6rem;
  }
  .images tr.used .c-name .fname,
  .images tr.used .c-desc {
    opacity: 0.55;
  }
  .images tbody tr:hover td {
    background: var(--soft);
  }
  .pair {
    display: inline-flex;
    gap: 0.35rem;
  }
  .pair .btn {
    min-height: 34px;
    padding: 0 0.6rem;
    font-size: 0.85rem;
    font-weight: 600;
  }
  .busy {
    opacity: 0.5;
    pointer-events: none;
  }
  .empty-list {
    text-align: center;
    color: var(--muted);
    padding: 2rem 0;
  }
  @media (max-width: 600px) {
    table.images,
    .images tbody {
      display: block;
    }
    .images thead {
      display: none;
    }
    .images tr {
      display: grid;
      grid-template-columns: 1fr auto;
      gap: 0.15rem 0.75rem;
      grid-template-areas: 'name name' 'desc desc' '. act';
      padding: 0.7rem 0.25rem;
      border-bottom: 1px solid var(--line);
    }
    .images td {
      display: block;
      padding: 0;
      border: 0;
      width: auto !important;
      background: none !important;
    }
    .images tr.current {
      background: #f0f4fb;
    }
    .images .c-name {
      grid-area: name;
    }
    .images .c-desc {
      grid-area: desc;
    }
    .images .c-desc:empty {
      display: none;
    }
    .images .c-act {
      grid-area: act;
      margin-top: 0.35rem;
    }
    .pair .btn {
      min-height: 40px;
      min-width: 3.5rem;
    }
  }
</style>
