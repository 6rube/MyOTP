# FreeOTP compatibility fixture

`freeotp-backup.xml` contains two synthetic test accounts, not real credentials.
Their shared secret is the public OTP test value `12345678901234567890`, and the
backup password is `fixture password 🔑`.

`FreeOtpBackup.java` generates the fixture using Java ObjectOutputStream,
PBKDF2-HMAC-SHA512, and AES-GCM with the field names and additional authenticated
data used by FreeOTP Android. It also verifies MyOTP exports independently of
the Rust decoder. It does not require Android or access a keyring.

To regenerate the fixture from the repository root:

```sh
javac -d /tmp tests/fixtures/FreeOtpBackup.java
java -cp /tmp FreeOtpBackup generate tests/fixtures/freeotp-backup.xml
```

The random salt, master key, nonces, and identifiers change on each generation.
