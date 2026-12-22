# libdvdread (gepinnt)

- Quelle: https://code.videolan.org/videolan/libdvdread.git
- Commit: 64e2c1fa (2026-12-17, „ifo: document the remaining DVD-Audio fields“), Version 8.0.0
  (Entwicklungsstand nach 7.1.1; NEWS/meson nennen 8.0.0, inkl. Soname-Bump wegen geänderter
  Strukturgroessen, u. a. rtav_vmgi_t mit s_avfit_sa/unknown_276 und 10-Bit-VOBU-Groesse)
- Kopiert aus `referenz/libdvdread`: `src/` (ohne `meson.build`, ohne `file/file_win32.c`), `COPYING`, `AUTHORS`, `README.md`.
- Hinzugefügt: `config.h` (von Hand statt meson), `src/dvdread/version.h` (aus `version.h.in`, 8.0.0).
- Unverändert sonst. Build: `rust/silberling-core/build.rs` (Crate `cc`), Symbole versteckt
  (`-fvisibility=hidden`, kein `DVDREAD_API_EXPORT`), damit sie nicht mit dem libdvdread in libVLC kollidieren.
- Rust-Bindings: `rust/silberling-core/src/dvdread/ffi.rs`, erzeugt mit `rust/silberling-core/tools/gen_dvdread_ffi.sh` (bindgen).
- Lizenz: GPL-2.0-or-later (siehe COPYING).

## Lokale Patches (bis Upstream fixt)

- `src/dvd_input.c`: Die komplette externe-Decoder-Unterstuetzung ist raus (Deklarationen,
  Wrapper-Funktionen, Struct-Member, Laufzeit-Nachladen). `dvdinput_setup` ruft immer
  `dvdinput_setup_builtin` auf. Fuer Silberling irrelevant: die App liefert sowieso nur
  unverschluesselte Sektoren.
- **Double-Free in `ifoRead_TT`-Audio-Fehlerpfaden entfernt** (Zeilen der Validierungsabzweige
  `end_sector < start_sector` und `cell_type > 2`): Die Zwei-`free()`-Paare vor `goto fail_audio`
  sind raus, `fail_audio` raeumt die Zeile `i` selbst ab (Schleife `j <= i`), sonst doppelte
  Freigabe von `atsi_track_timestamp_rows`/`atsi_track_pointer_rows` → Prozessabbruch bei
  manipulierten DVD-Audio-Daten. Gemeldet von Codacy (HIGH RISK) und SonarCloud (BLOCKER
  c:S3520) im PR #1903. Upstream-Report ausstehend (code.videolan.org, 64e2c1fa).
