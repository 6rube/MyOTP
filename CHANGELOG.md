# Changelog

## 0.1.2 - 2026-11-25

- Search saved accounts by name or identity.
- Edit account details, OTP settings, and icons. Leave the secret blank to keep
  the saved secret.
- Copy OTP codes with a dedicated clipboard button. Copying an already visible
  HOTP code reuses that code without advancing its counter again.
- Open Edit and Delete from the vertical three-dot menu beside each account.
  Deleting an account requires confirmation.
- Use the square PNG logo for the launcher, startup splash, and in-app icon.
- Preserve the latest HOTP counter when editing account details and reject
  conflicting updates.
- Align Debian package and AppStream release metadata with the application
  version. Build amd64 and arm64 Debian packages for version tags with or without
  a `v` prefix, and include SHA-256 checksums with CI artifacts.

Debian CI packages target Debian unstable. Build on your target Debian/FuriOS
release for compatible system libraries. Account secrets remain in the system
keyring when upgrading.
