# MyOTP
OTP client for Linux mobile

Use **+ → QR-Code** to scan an authenticator setup QR code with the camera.
Valid QR codes are accepted automatically: the imported name, identity, secret,
and OTP settings are saved in the system keyring, the dialog closes, and the
account appears in the main list. The camera stops after a successful scan,
when you go back, or when you close the dialog. If saving fails, the scanner
shows the error and lets you scan again to retry.

Manual entry defaults to TOTP, with 6 digits, SHA-1, and a 30-second interval.
HOTP remains available when required by your service. Both the manual and
camera pages have a Back button to return to the entry-method selection.

The scanner supports individual `otpauth://totp/…` and `otpauth://hotp/…` codes.
Bulk Google Authenticator migration QR codes are not supported by the camera;
the Import menu can read their URI contents from a text file.

Building requires Rust, GTK 4 development libraries, and GStreamer core, app,
and video development libraries. Camera scanning also needs the GStreamer base
and good plugins and a camera source supported by GStreamer. Mobile devices
using libcamera may additionally need the GStreamer libcamera plugin.

Run with `cargo run`. Run the tests with `cargo test`; camera pipeline tests use
synthetic video and do not access a physical camera.

The header menu contains **Import**, **Export**, and **About MyOTP**.
Choose a format, then select a local file:

- **FreeOTP (encrypted)**: FreeOTP Android 2.x's password-protected manual backup.
  Import asks for the backup password; export also asks you to confirm it.
- **Aegis JSON (unencrypted)**: imports and exports standard Aegis JSON vaults.
  Encrypted Aegis backups are not supported; select unencrypted JSON when
  exporting from Aegis. Icons, groups, notes, and favorites are not transferred.
- **Google migration text (unencrypted)**: imports and exports text files with
  one `otpauth-migration://offline?data=…` URI per line. Include the contents of
  every QR code in a multi-part export. Incomplete or conflicting batches are
  rejected before saving accounts; repeated identical parts are ignored.
  Export uses batches of ten accounts and preserves supported algorithms,
  digit counts, and HOTP counters. Custom TOTP intervals cannot be represented;
  use Aegis or FreeOTP for those accounts. This option transfers URI text, not
  QR images: Google Authenticator itself scans QR codes, so these exported URIs
  need to be rendered as QR codes by a trusted local tool to import there.
  Camera scanning of Google bulk migration codes is not yet supported.
- **otpauth:// text (unencrypted)**: one standard TOTP or HOTP URI per line.
  Blank lines are ignored. Export requires a nonempty identity and labels without
  colons or surrounding whitespace; use Aegis or FreeOTP for other labels.
  Google Authenticator migration files and QR codes are a different format.

Unencrypted files expose your OTP secrets to anyone who can read them. The app
shows this notice before export. Keep these files secure and delete temporary
transfer copies when finished.

FreeOTP exports use fresh encryption keys and private file
permissions. The filename ends in `.xml`, as in FreeOTP, but the manual backup
is a Java-serialized map rather than XML text.

Import validates the entire file (and decrypts FreeOTP backups) before adding any accounts.
Existing accounts are kept; matching entries are skipped, preserving their
current HOTP counters. If the keyring fails during import, the app reports how
many accounts were saved so you can retry. Export reads HOTP counters without
advancing them.

Compatibility covers TOTP/HOTP accounts with 6 or 8 digits and SHA-1, SHA-256,
or SHA-512. Unsupported algorithms and Steam's custom codes produce an error.
Android automatic-backup XML, older FreeOTP unencrypted exports, and FreeOTP+
JSON are not supported. FreeOTP-specific images and lock settings are
not transferred. In FreeOTP backups, token secrets are encrypted, while account
names and OTP settings remain readable.

The FreeOTP format follows [FreeOTP's persistence and encryption code](https://github.com/freeotp/freeotp-android/tree/8ad601d1ecb5599e5e3bf4651ede20471dddfce3/mobile/src/main/java/org/fedorahosted/freeotp).
The additional formats follow the [Aegis vault specification](https://github.com/beemdevelopment/Aegis/blob/master/docs/vault.md)
and [standard OTP URI format](https://github.com/google/google-authenticator/wiki/Key-Uri-Format).
Google migration follows [Aegis's Protobuf schema](https://github.com/beemdevelopment/Aegis/blob/master/app/src/main/proto/google_auth.proto).
Tests include a Java-generated backup. With a Java JDK installed, run
`cargo test java_can_decrypt_exported_backup -- --ignored` to check that Java
can deserialize and decrypt a MyOTP export.

sudo apt update
sudo apt install \
  build-essential pkg-config \
  libgdk-pixbuf-2.0-dev libgtk-4-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good

## Debian / FuriOS package

Run `./scripts/build-deb.sh` in a Debian environment with Rust/Cargo 1.92 or newer
and the packaging dependencies installed. Packages are written to `target/debian/`.
See [Debian build instructions](debian/README.md) for dependencies, installation,
and native arm64 builds for FLX1s. The repository also includes Debian package CI.

The existing SVG logo is embedded for the window and About dialog, including
when using `cargo run`. The Debian package also installs it as the launcher icon.
Building the embedded resource requires `glib-compile-resources`
(`libglib2.0-dev-bin` on Debian).
