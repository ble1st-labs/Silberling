# Silberling

Silberling (German for "silver disc") is a free, open-source Android app to **play and burn
DVDs** with an external USB DVD drive — no computer needed. It is part of a personal suite of
small, self-contained Android apps (AppStore, Dateimanager, Galerie, Kalender, Nachrichten,
Telefon, Betrachter, Netzwerkzeug …), each living in its own repository.

## Features

- **DVD playback** over USB-OTG: real menus and titles via libVLC's dvdnav, fed by a
  seekable proxy file descriptor. Resume points, audio/subtitle/menu language, PiP,
  hardware-key navigation (D-pad, remote, gamepad).
- **Data discs and ISO images**: browse UDF and ISO 9660 file systems of discs and images,
  export single files.
- **Burning**: burn ISO 9660/UDF images or whole folders as UDF 1.02 (with ISO 9660/Joliet
  bridge) to CD-R/RW and DVD±R/RW, with simulation mode, verify-after-burn, blank
  inspection and speed control.
- **Diagnostics**: disc listing, IFO analysis via libdvdread (titles, chapters, streams),
  read test with encryption/scratch statistics, an in-app log system that can export a full
  session log for problem reports.

## Encrypted discs

Commercial DVDs are usually encrypted. Silberling's own code contains no decryption. When
an encrypted disc is detected — the drive refuses encrypted sectors (SCSI 6F/03), or an
ISO image delivers sectors with the scrambling bits set — playback is refused with a
notice. The check is not limited to the first sector: every block of the playback stream
is inspected, and the first encrypted sector ends the stream, so encrypted content never
reaches the player. Unencrypted discs — DVD-Rs you burned yourself, video DVDs without
encryption, data discs, ISO images — play normally.

Silberling cannot decrypt anything. The file explorer exports raw data only; there is
no disc-to-disc copy function.

## Legal notice

- **Intended use.** Playing and burning discs you own or are otherwise entitled to use.
  Silberling does not circumvent copy protection. Laws differ by country; check yours.
  This notice is a description of the app's behaviour, not a legal assessment.
- **Third-party components.** libVLC (LGPL-2.1) is used unmodified, exactly as published
  on Maven Central. Like every upstream libVLC build, that artifact statically embeds
  libdvdcss, so the library is part of the APK. Silberling's own code contains no
  decryption, refuses encrypted discs at stream open and inspects every block of the
  stream, so libdvdcss never receives encrypted data through this app; removing it
  entirely would require building libVLC without libdvdcss. libdvdread is vendored under
  GPL-2.0-or-later (with the external-decoder loading removed, see its PINNED.md).
  License texts and full attributions:
  [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
- **No warranty; use at your own responsibility.** The authors of Silberling
  do not encourage any use that violates applicable law.

## Building

```bash
./gradlew :app:assembleDebug      # debug APK (builds the Rust core via cargo-ndk)
./gradlew :app:testDebugUnitTest  # JVM unit tests
./gradlew lint                    # Android Lint
cd rust && cargo test && cargo clippy --all-targets   # host-side Rust tests and lints
```

Requires an Android SDK (NDK 28.x) and a Rust toolchain; `local.properties` points to
your SDK. Release signing secrets are never committed — see `app/build.gradle.kts`.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). Third-party components and their licenses are
listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
