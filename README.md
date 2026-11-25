<p align="center">
  <img src="data/logo.svg" alt="MyOTP logo" width="120">
</p>

# MyOTP

A simple OTP authenticator for Linux phones and desktops.

Current version: **0.1.2**. See the [release notes](CHANGELOG.md).

## Install from a release

On Debian or FuriOS, download the `.deb` for your device from
[Releases](https://github.com/6rube/MyOTP/releases):

- **arm64** for FLX1s and other ARM64 devices.
- **amd64** for x86-64 PCs.

Choose a release compatible with your distribution, then open a terminal in
the download folder and install it, replacing the filename below:

```sh
sudo apt install ./myotp_VERSION_ARCH.deb
```

Launch **MyOTP** from your app menu. A running system keyring, such as GNOME
Keyring, is required to save accounts.

On Arch Linux, use the source build instructions below.

## Features

- Generate time-based (TOTP) and counter-based (HOTP) codes.
- Add accounts by scanning a QR code or entering details manually.
- Search accounts by name or identity using the search bar above the list.
- Copy OTP codes to the clipboard with the copy button beside an entry.
- Edit or delete saved accounts using the three-dot menu beside an entry.
- Store account secrets in the system keyring.
- Import and export encrypted FreeOTP Android 2.x backups, unencrypted Aegis JSON,
  Google migration text, and `otpauth://` text files.
- Support 6- and 8-digit codes with SHA-1, SHA-256, or SHA-512.
- A mobile-friendly GTK interface.

Google migration imports use text files; the camera scans individual account
QR codes. Unencrypted exports contain your OTP secrets—keep them private.

FreeOTP 1.x backups are not supported; the encrypted FreeOTP format requires
FreeOTP Android 2.x.

When editing an account, leave the secret field blank to keep its current secret.
Icons are saved locally with each keyring entry; backup formats transfer account
details and OTP settings but do not include these icon choices.

## Build from source

Dependencies:

- Rust and Cargo **1.92 or newer**.
- A C compiler, build tools, Git, and `pkg-config`.
- GTK 4, GLib resource tools, and GdkPixbuf.
- GStreamer core, app, and video libraries, plus the base and good plugins.
- A running Secret Service keyring, such as GNOME Keyring, to save accounts.

**Debian / FuriOS**

```sh
sudo apt update
sudo apt install build-essential git cargo rustc pkg-config \
  libgtk-4-dev libglib2.0-dev-bin libgdk-pixbuf-2.0-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good gnome-keyring
```

Check `rustc --version` and `cargo --version`; older distributions may need a
newer Rust toolchain.

**Arch Linux**

```sh
sudo pacman -Syu --needed base-devel git rust pkgconf gtk4 glib2 glib2-devel \
  gdk-pixbuf2 gstreamer gst-plugins-base-libs gst-plugins-base \
  gst-plugins-good gnome-keyring
```

Camera scanning needs a camera supported by GStreamer. Some mobile devices
also need the GStreamer libcamera plugin.

**Build and run**

```sh
git clone https://github.com/6rube/MyOTP.git
cd MyOTP
cargo build --release --locked
./target/release/myotp
```

Run tests with `cargo test --locked`.

To build a `.deb`, follow the [Debian packaging instructions](debian/README.md).
Packaging requires a Debian environment; on Arch, use a Debian container.
