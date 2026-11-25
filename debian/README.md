# Building a Debian package

Build on the Debian/FuriOS release and architecture on which you will install
MyOTP. For FLX1s, build natively on the phone or in a matching arm64 environment.
An amd64 package from a PC will not run on the phone. Building against newer
libraries can also produce a package that an older device cannot install.

The locked GTK/GStreamer Rust crates require Rust and Cargo 1.92 or newer.
Check `rustc --version` and `cargo --version`; older Debian releases may need
newer distribution packages. Do not bypass missing build dependencies.

Install the build dependencies:

```sh
sudo apt update
sudo apt install build-essential debhelper cargo rustc pkg-config \
  libgtk-4-dev libglib2.0-dev-bin libgdk-pixbuf-2.0-dev libgstreamer1.0-dev \
  libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base \
  gstreamer1.0-plugins-good desktop-file-utils appstream
./scripts/build-deb.sh
```

The helper verifies build dependencies, copies source into an isolated directory
under `target/debian`, fetches the locked Cargo dependencies, and runs
`dpkg-buildpackage --build=binary --no-sign`. The package build itself runs Cargo
with `--frozen` and no network access. Tests run before packaging. Build artifacts,
including `myotp_0.1.2-1_arm64.deb` on arm64, appear in `target/debian/`.
No root access is needed to build. Install the appropriate binary package with:

```sh
sudo apt install ./target/debian/myotp_0.1.2-1_arm64.deb
```

The package installs the executable, launcher, scalable icon, AppStream metadata,
license, README, and changelogs.
Debhelper computes runtime library dependencies from the binary; GStreamer camera
plugins are listed explicitly. A running Secret Service provider (for example,
GNOME Keyring) is required to save accounts. The optional libcamera plugin depends
on the device's camera stack. Package upgrades/removal do not delete keyring data.

The GitHub Actions workflow builds amd64 and arm64 packages on Debian unstable
for pull requests touching packaging or application files, version tags, and
manual runs. Tags may use `0.1.2` or `v0.1.2`; the workflow checks the tag against
the release metadata. Artifacts include packages, build metadata, and per-architecture
SHA-256 checksum files. Those artifacts target unstable, not necessarily the FuriOS release
on your device. The workflow verifies package installation inside its disposable
build container; it does not publish releases or install anything on your device.

This is a local binary packaging workflow, not a Debian archive submission.
A source-package submission additionally needs vendored or Debian-packaged Rust
dependencies and their complete licensing inventory. The current helper downloads
crates during preparation and does not produce an offline source package. Keep
`Cargo.toml`, `Cargo.lock`, `debian/changelog`, `CHANGELOG.md`, and AppStream release
metadata in sync when making releases; `sh scripts/check-release.sh` verifies them.

## Preparing release 0.1.2

1. Run `sh scripts/check-release.sh 0.1.2`, `cargo fmt --check`, and
   `cargo test --locked`. With a Java JDK installed, also run
   `cargo test --locked -- --include-ignored` to verify FreeOTP export compatibility.
2. Build packages with `./scripts/build-deb.sh` in a matching Debian environment,
   or run the Debian package workflow manually for both architectures.
   After pushing release changes, select **Actions → Debian package → Run workflow**
   and choose `main`, or run `gh workflow run debian.yml --ref main`.
   **Re-run jobs** on an older run rebuilds that run's original commit; it does
   not pick up the latest changes from `main`.
3. Install the appropriate package on a test device. Check account search,
   reveal/copy, Edit/Delete, camera scanning, and import/export before tagging.
4. Commit the release preparation and push tag `0.1.2`. This starts the amd64 and
   arm64 package builds. The workflow does not publish a GitHub release.
5. Download both successful workflow artifacts. Use the 0.1.2 entry in
   [CHANGELOG.md](../CHANGELOG.md) as the release notes and attach the `.deb` files
   and `SHA256SUMS-*` files to the GitHub release. State that these packages target
   Debian unstable. With the packages and checksum file in the same directory,
   verify downloads using `sha256sum -c SHA256SUMS-arm64` (or `SHA256SUMS-amd64`).
