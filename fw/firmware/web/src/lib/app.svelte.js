// State shared by the components: the device status (polled) and the error
// shown under the header.

import { api } from './api.js';
import { POLL_MS } from './config.js';

export const app = $state({
  status: null, // the last /api/status reply; null until the first one
  error: '', // shown under the header; empty hides it
  saved: null, // after saving WiFi setup: the message shown while the device restarts
});

export function showError(message) {
  app.error = message;
}

// Runs a user action: clears the last error, shows a new one.
export async function runCatchingError(action) {
  showError('');
  try {
    await action();
    return true;
  } catch (e) {
    showError(e.message);
    return false;
  }
}

export async function refreshStatus() {
  app.status = await api('GET', '/api/status');
}

let timer = null;
let pollFailed = false;

// A polling error clears itself once the device answers again.
async function pollStatus() {
  try {
    await refreshStatus();
    if (pollFailed) {
      showError('');
      pollFailed = false;
    }
  } catch (e) {
    pollFailed = true;
    showError(e.message);
  }
}

export function startPolling() {
  let _ = pollStatus();
  timer = setInterval(pollStatus, POLL_MS);
}

export function stopPolling() {
  clearInterval(timer);
}
