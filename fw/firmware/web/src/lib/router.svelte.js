// Hash routing: #/ drives, #/drive/N image selection, #/about.

import { DRIVE_COUNT } from './config.js';

// maps a location hash to a view name (in case of drive, the drive number is also parsed)
function parse(hash) {
  if (hash === '#/about') {
    return { view: 'about' };
  }
  const m = hash.match(/^#\/drive\/(\d)$/);
  if (m && +m[1] < DRIVE_COUNT) {
    return { view: 'images', drive: +m[1] };
  }
  return { view: 'drives' };
}

export const router = $state({ route: parse(location.hash) });

addEventListener('hashchange', () => {
  router.route = parse(location.hash);
});

// The current view was opened from within the page, so the drives are the
// history entry below it.
let pushed = false;

export function navigate(hash) {
  pushed = true;
  location.hash = hash;
}

// Back to the drives, through history when the page put the view there.
// If the view was loaded directly, go to the root.
export function goHome() {
  if (pushed) {
    pushed = false;
    history.back();
  } else {
    location.replace('#/');
  }
}

// The drives are on screen: there's nothing to go back to.
export function atHome() {
  pushed = false;
}
