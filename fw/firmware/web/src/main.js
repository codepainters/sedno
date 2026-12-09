// Entry point: mounts the UI after the icon sprite in index.html, starts polling.

import { mount } from 'svelte';
import App from './components/App.svelte';
import { startPolling } from './lib/app.svelte.js';

mount(App, { target: document.body });
startPolling();
