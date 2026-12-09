// The device's JSON API (see fw/firmware/src/http.rs).

// The API's error codes (`reply_error` in src/http.rs), with their messages in Polish.
const ERRORS = {
  err_no_card: 'Brak karty SD.',
  err_bad_image_name: 'Nieprawidłowa nazwa obrazu.',
  err_image_not_found: 'Nie znaleziono obrazu.',
  err_bad_image: 'Nieprawidłowy obraz dysku.',
  err_bad_drive: 'Nie ma takiego napędu.',
  err_image_in_use: 'Obraz jest już używany w innym napędzie.',
  err_internal: 'Błąd wewnętrzny.',
  err_card_io: 'Błąd karty SD.',
  err_storage_busy: 'Karta SD jest zajęta, spróbuj ponownie.',
  err_setup_mode: 'Sedno jest w trybie konfiguracji WiFi.',
  err_not_setup_mode: 'Ustawienia WiFi można zmienić tylko w trybie konfiguracji.',
  err_bad_wifi_settings: 'Nieprawidłowe ustawienia WiFi.',
  err_wifi_save: 'Nie udało się zapisać ustawień WiFi.',
  err_scan_timeout: 'Skanowanie sieci trwało zbyt długo.',
  err_bad_request: 'Nieprawidłowe żądanie.',
};

export async function api(method, path, body) {
  const options = { method };
  if (body !== undefined) {
    options.body = JSON.stringify(body);
  }

  let response;
  try {
    response = await fetch(path, options);
  } catch {
    throw new Error('Brak połączenia z Sedno.');
  }

  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new Error(ERRORS[data.error] ?? data.error ?? `HTTP ${response.status}`);
  }
  return data;
}
