<script>
  import { app, showError } from '../lib/app.svelte.js';
  import Icon from './Icon.svelte';
</script>

<div class="alert" id="error" role="alert" hidden={!app.error}>
  <span id="error-text">{app.error}</span>
  <button class="x" id="error-close" title="Zamknij" aria-label="Zamknij" onclick={() => showError('')}>
    <Icon name="close" />
  </button>
</div>

<style>
  .alert {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    max-width: 46rem;
    margin: 1rem auto 0;
    padding: 0.6rem 0.6rem 0.6rem 0.9rem;
    background: var(--red-bg);
    color: var(--red);
    border: 1px solid #f6c7c1;
    border-radius: 6px;
  }
  .alert span {
    flex: 1;
    padding-top: 0.1rem;
  }
  .alert button {
    color: var(--red);
  }
  @media (max-width: 48rem) {
    .alert {
      margin: 1rem 1rem 0;
    }
  }
  .x {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex: none;
    border: 0;
    border-radius: 4px;
    background: none;
    cursor: pointer;
  }
  .x:hover {
    background: rgb(0 0 0 / 0.06);
  }
  .x:focus-visible {
    outline: 2px solid var(--navy);
    outline-offset: 2px;
  }
</style>
