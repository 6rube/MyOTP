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
Bulk Google Authenticator migration QR codes are not supported.

Building requires Rust, GTK 4 development libraries, and GStreamer core, app,
and video development libraries. Camera scanning also needs the GStreamer base
and good plugins and a camera source supported by GStreamer. Mobile devices
using libcamera may additionally need the GStreamer libcamera plugin.

Run with `cargo run`. Run the tests with `cargo test`; camera pipeline tests use
synthetic video and do not access a physical camera.

The header menu contains **Import**, **Export**, and **About MyOTP**.
Import and export use FreeOTP Android 2.x's password-protected manual backup
format. Select a local file and enter the backup password; export also asks you
to confirm the password. Exports use fresh encryption keys and private file
permissions. The filename ends in `.xml`, as in FreeOTP, but the manual backup
is a Java-serialized map rather than XML text.

Import validates and decrypts the entire backup before adding any accounts.
Existing accounts are kept; matching entries are skipped, preserving their
current HOTP counters. If the keyring fails during import, the app reports how
many accounts were saved so you can retry. Export reads HOTP counters without
advancing them.

Compatibility covers TOTP/HOTP accounts with 6 or 8 digits and SHA-1, SHA-256,
or SHA-512. Unsupported algorithms and Steam's custom codes produce an error.
Android automatic-backup XML, older unencrypted exports, and FreeOTP+ JSON are
not supported by this importer. FreeOTP-specific images and lock settings are
not transferred. As in FreeOTP, token secrets are encrypted, while account
names and OTP settings remain readable in the backup.

The format follows [FreeOTP's persistence and encryption code](https://github.com/freeotp/freeotp-android/tree/8ad601d1ecb5599e5e3bf4651ede20471dddfce3/mobile/src/main/java/org/fedorahosted/freeotp).
Tests include a Java-generated backup. With a Java JDK installed, run
`cargo test java_can_decrypt_exported_backup -- --ignored` to check that Java
can deserialize and decrypt a MyOTP export.
