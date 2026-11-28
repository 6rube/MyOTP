# Debian package

Build on the target Debian release and architecture (arm64).
Requires Rust and Cargo 1.92 or newer.

```sh
sudo apt update
sudo apt install build-essential debhelper cargo rustc pkg-config \
  libgtk-4-dev libglib2.0-dev-bin libgdk-pixbuf-2.0-dev libgstreamer1.0-dev \
  libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base \
  gstreamer1.0-plugins-good desktop-file-utils appstream
./scripts/build-deb.sh
```

Packages land in `target/debian/`. Install the `.deb` for your architecture:

```sh
sudo apt install ./target/debian/myotp_0.1.2-1_arm64.deb
```

Saving accounts requires a running Secret Service provider, such as GNOME Keyring.
