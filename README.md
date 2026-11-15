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
