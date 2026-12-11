# Sedno – Instrukcja użytkownika

## Wprowadzenie

Na co pozwala Sedno:

* emulacja 4 napędów jednocześnie, zarówno odczyt, jak i zapis
* wsparcie obrazów dyskietek w formacie *EXTENDED CPC DSK* i *raw*
* sterowanie (wybór obrazu dla każdego z napędów) z użyciem interfejsu webowego poprzez sieć WiFi lub programu Sedno Menu działającego na Meritum
* restart Meritum z poziomu Sedno Menu lub interfejsu webowego
* aktualizowanie firmware'u poprzez plik na karcie SD

Obecne ograniczenia / potencjalne problemy:

* przy starcie Meritum konfiguruje stację w trybie FM – 1 strona, 40 ścieżek, 10 sektorów na ścieżkę, 256 bajtów na sektor (100 kB). Jednak wszystkie obrazy, jakimi dysponuję, są w formacie MFM – 18 sektorów na ścieżkę, 180 kB pojemności, tego formatu też spodziewa się MERDOS. Z tego względu w oprogramowaniu przyjęto na stałe format 18 sektorów / 40 ścieżek – jeśli zajdzie potrzeba wspierania jakiegokolwiek innego formatu, będzie to wymagało modyfikacji oprogramowania.
* oprogramowanie wspiera komendę `FORM` (formatowanie dyskietki), ale nie ma możliwości utworzenia przy tym na karcie nowego obrazu dyskietki – sformatować można jedynie istniejące obrazy. Należy więc przygotować sobie na karcie kilka pustych obrazów – to coś jak wycieczka na giełdę po paczkę dyskietek :) Najprościej utworzyć plik *raw* o rozmiarze dokładnie 184 320 bajtów (np. `truncate -s 184320 pusty.img`) lub skopiować dowolny istniejący obraz.
* Sedno teoretycznie może połączyć się z Internetem przez sieć WiFi, co pozwoliłoby np. na pobieranie obrazów dysków lub dostęp do Internetu z poziomu programów na Meritum, jednak jest to bardzo niszowy temat, moim zdaniem niewart realizacji.

### Obrazy dyskietek

Sedno wspiera dwa formaty plików z obrazami dyskietek:

* *EXTENDED CPC DSK* (pliki z rozszerzeniem `.dsk`) – format preferowany ze względu na możliwość zapisywania metadanych sektorów (patrz niżej).

* *raw* (pliki z rozszerzeniem `.img`) – format zawierający wyłącznie dane sektorów – kolejno sektory 1..18 ścieżki 0, następnie sektory 1..18 ścieżki 1 itd. Plik w tym formacie ma wielkość dokładnie 40 * 18 * 256 = 184 320 bajtów (180 kB).

System MERDOS (a także jego pierwowzór – TRSDOS) używa dość nietypowej funkcji kontrolera 8272 – sektory na dyskietce mogą być oznaczane jako *deleted* (tzw. *Deleted Data Address Mark*). Można to traktować jako dodatkowy bit numeru sektora – gdy kontroler chce odczytać sektor oznaczony jako *deleted*, sektory nieoznaczone jako *deleted* są pomijane i vice versa.

Aby poprawnie emulować tę funkcję kontrolera, konieczne jest zapisanie informacji o statusie *deleted* w pliku obrazu – jest to możliwe w przypadku plików `.dsk`, natomiast pliki *raw* (niezawierające jakichkolwiek metadanych) nie dają takiej możliwości. W przypadku tych plików przyjęto w kodzie sztywne założenie, że sektory 9..18 na ścieżce 9 zawsze mają status *deleted* – tak jak oczekuje tego MERDOS/TRSDOS.

## Przygotowanie urządzenia

Sedno podłącza się bezpośrednio do złącza stacji dysków (DB25) Meritum, nie wymaga zewnętrznego zasilania.

### Przygotowanie karty SD

Karta microSD powinna zawierać jedną partycję sformatowaną w formacie FAT32. Obrazy dyskietek (pliki `.img` lub `.dsk`) należy umieszczać w katalogu `meritum`.

Dodatkowo obok samych obrazów można też umieszczać pliki z dodatkowym sufiksem `.nfo` (np. `gry2.dsk.nfo` dla obrazu `gry2.dsk`), zawierające opis obrazu – są to pliki w uproszczonym formacie `ini`:

```toml
[image]
description = "MER-DOS + menu + kilka gier"
```

Opis obrazu odczytany z pliku `.nfo` jest wyświetlany na liście obrazów do wyboru, zarówno w panelu webowym, jak i w programie Sedno Menu. Opis może mieć maksymalnie 128 znaków (dłuższy zostanie obcięty). W nazwach sekcji i kluczy rozróżniane są wielkie i małe litery.

### Konfigurowanie sieci WiFi

Po wgraniu firmware'u WiFi jest domyślnie wyłączone – aby korzystać z interfejsu webowego, należy najpierw skonfigurować sieć.

Naciśnięcie i przytrzymanie przycisku przez 5 sekund powoduje restart urządzenia w trybie konfigurowania sieci WiFi. W trybie tym obie diody LED migają jednocześnie, emulacja stacji jest nieaktywna, a przycisk jest ignorowany. Urządzenie uruchamia punkt dostępowy o nazwie `Sedno-XXXX` (gdzie `XXXX` to ostatnie 4 cyfry szesnastkowe adresu MAC) i haśle `sedno-setup`.

Po połączeniu się z punktem dostępowym należy otworzyć w przeglądarce adres http://192.168.4.1, gdzie możliwy będzie wybór trybu pracy – punkt dostępowy (Access Point) lub klient istniejącej sieci – oraz podanie SSID (1–32 znaki) i hasła (puste dla sieci otwartej lub 8–63 znaki). Możliwe jest też całkowite wyłączenie WiFi (w takim wypadku zmiana obrazów dyskietek będzie możliwa jedynie za pomocą programu Sedno Menu).

Zapisanie konfiguracji powoduje restart urządzenia w normalnym trybie pracy. Aby opuścić tryb konfiguracji bez zmian, wystarczy odłączyć zasilanie.

### Aktualizacja firmware'u

Sedno umożliwia aktualizowanie firmware'u poprzez umieszczenie pliku z aktualizacją w głównym katalogu karty SD i restart urządzenia. Obecność pliku jest sprawdzana tylko przy starcie urządzenia (karta musi być już włożona).

Plik aktualizacji musi mieć nazwę `sedno_fw.bin`. W trakcie procesu aktualizacji diody LED migają naprzemiennie, następnie Sedno uruchamia się ponownie (może być konieczny restart Meritum, który przy starcie "nie widział" urządzenia – w trakcie aktualizowania emulacja stacji jest nieaktywna).

Nazwa pliku na karcie zostaje zmieniona, by uniknąć powtórnej aktualizacji po restarcie. Nowa nazwa to:

* `sedno_fw.ok` – jeśli aktualizacja przebiegła pomyślnie
* `sedno_fw.skip` – jeśli plik aktualizacji zawiera tę samą wersję oprogramowania, jakiej urządzenie już używa
* `sedno_fw.bad` – jeśli plik aktualizacji nie jest poprawny (zły format, suma kontrolna itp.)

Jeśli aktualizacja nie powiedzie się z przyczyn niezależnych od pliku (np. błąd zapisu pamięci flash), nazwa pliku pozostaje bez zmian i aktualizacja zostanie ponowiona przy następnym starcie.

## Użytkowanie

### Interfejs fizyczny

Sedno wyposażone jest w dwie diody LED – czerwoną i zieloną, oraz jeden przycisk.

| Diody LED | Znaczenie |
|---|---|
| zielona świeci | gotowość, brak aktywności |
| zielona miga | operacje dyskowe |
| czerwona świeci | brak karty SD lub błąd karty |
| czerwona szybko miga przez ok. 1 s | nie udało się zamontować obrazu `boot` |
| obie migają jednocześnie | tryb konfigurowania WiFi |
| migają naprzemiennie | aktualizacja firmware'u |

Przytrzymanie przycisku przez 5 sekund powoduje uruchomienie trybu konfigurowania WiFi, jak opisano wyżej. Krótkie przyciśnięcie powoduje próbę zamontowania (w trybie odczytu i zapisu) obrazu `boot.dsk` lub – jeśli go nie ma – `boot.img` z katalogu `meritum` w napędzie 0 i (w przypadku powodzenia) reset komputera. W przypadku niepowodzenia (brak pliku `boot.dsk` i `boot.img` lub niepoprawny plik) czerwona dioda szybko miga przez ok. 1 sekundę, by zasygnalizować niepowodzenie, w takiej sytuacji nie jest też wykonywany reset komputera.

Podstawowe zastosowanie tej funkcji to powrót do Sedno Menu, co pozwala na szybki wybór obrazu dyskietki, z której chcemy załadować oprogramowanie, nic jednak nie stoi na przeszkodzie, by obraz `boot` był dowolnym innym bootowalnym obrazem dyskietki.

Wybór obrazów w napędach (dokonany za pomocą interfejsu webowego, Sedno Menu lub przycisku) jest zapamiętywany i przywracany po ponownym włączeniu urządzenia. Wyjęcie karty SD w trakcie pracy powoduje opróżnienie wszystkich napędów – po ponownym włożeniu karty obrazy nie są przywracane automatycznie, należy je zamontować ponownie lub zrestartować Sedno.

### Interfejs webowy

Interfejs webowy dostępny w przeglądarce przez sieć WiFi pozwala na wybór pliku z obrazem dyskietki dla każdego z 4 wirtualnych napędów oraz reset komputera Meritum. Jeśli skonfigurowano tryb Access Point, urządzenie używa adresu IP 192.168.4.1, w przypadku trybu klienta sieci WiFi adres IP jest pobierany z serwera DHCP (nie ma możliwości konfiguracji ręcznej). W obu trybach Sedno odpowiada na zapytania mDNS, jest więc osiągalne pod adresem [http://sedno.local](http://sedno.local).

Pliki obrazów można montować w trybie tylko do odczytu (`R/O`) lub odczytu i zapisu (`R/W`). Dany plik może być użyty jednocześnie w kilku napędach w trybie tylko do odczytu. Plik zamontowany w trybie odczytu i zapisu nie może być jednocześnie użyty w żadnym innym napędzie (również w trybie tylko do odczytu).

### Program Sedno Menu

Sterowanie urządzeniem jest też możliwe wprost z Meritum, przy użyciu programu Sedno Menu. W standardowej konfiguracji obraz zawierający Sedno Menu jest zapisany na karcie jako `meritum/boot.img`, program jest więc uruchamiany automatycznie po naciśnięciu przycisku urządzenia (co powoduje zamontowanie obrazu w napędzie 0 i reset Meritum). Obraz `boot.img` z Sedno Menu można pobrać na stronie [releases](https://github.com/codepainters/sedno/releases) projektu.

Ekran startowy Sedno Menu pokazuje obrazy zamontowane w poszczególnych napędach i pozwala na:

* przejście do ekranu wyboru obrazu dla wybranego napędu (klawisz `0`, `1`, `2` lub `3`)
* wyświetlenie ekranu z informacjami o projekcie i wersji firmware'u (klawisz `I`)
* reset Meritum (klawisz `R`)

Po wybraniu napędu program wyświetla ekran z listą obrazów do wyboru. Operacje dostępne na tym ekranie:

* wybór obrazu z listy w trybie odczytu i zapisu (klawisz `A`..`J`)
* wybór obrazu z listy w trybie tylko do odczytu (klawisz `A`..`J` z wciśniętym `SHIFT`)
* usunięcie wirtualnej dyskietki z napędu (klawisz `X`)
* nawigacja do, odpowiednio, poprzedniej i następnej strony, jeśli lista obrazów nie mieści się na jednym ekranie (klawisze `,` i `.`)
* powrót do głównego ekranu bez zmiany obrazu w napędzie (klawisz `BREAK`)

Po wybraniu obrazu lub usunięciu dyskietki program wraca do ekranu startowego.
