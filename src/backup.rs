use std::{collections::BTreeMap, error::Error};

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use data_encoding::BASE32_NOPAD;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::otp::{Account, Algorithm, OtpKind, decode_secret};

mod java_map;

pub type BackupResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
pub const MAX_FILE_SIZE: usize = 16 * 1024 * 1024;
const ITERATIONS: u32 = 100_000;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncryptedKey {
    m_cipher_text: Vec<i8>,
    m_parameters: Vec<i8>,
    m_cipher: String,
    m_token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MasterKey {
    m_encrypted_key: EncryptedKey,
    m_algorithm: String,
    m_iterations: u32,
    m_salt: Vec<i8>,
}

#[derive(Serialize, Deserialize)]
struct Token {
    algo: Option<String>,
    #[serde(rename = "issuerExt")]
    issuer: Option<String>,
    #[serde(rename = "issuerInt")]
    issuer_parameter: Option<String>,
    label: Option<String>,
    period: Option<u64>,
    digits: Option<u32>,
    #[serde(rename = "type")]
    kind: String,
    counter: Option<u64>,
}

fn random_bytes<const N: usize>() -> BackupResult<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| "Could not generate secure random data.")?;
    Ok(bytes)
}

fn signed(bytes: &[u8]) -> Vec<i8> {
    bytes.iter().map(|byte| *byte as i8).collect()
}
fn unsigned(bytes: &[i8]) -> Vec<u8> {
    bytes.iter().map(|byte| *byte as u8).collect()
}

fn encrypt(key: &[u8], plaintext: &[u8], algorithm: &str) -> BackupResult<EncryptedKey> {
    let nonce = random_bytes::<12>()?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid encryption key.")?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: algorithm.as_bytes(),
            },
        )
        .map_err(|_| "Could not encrypt backup.")?;
    // Android encodes GCM parameters as DER: SEQUENCE { nonce OCTET STRING, tag length INTEGER }.
    let mut parameters = vec![0x30, 0x11, 0x04, 0x0c];
    parameters.extend_from_slice(&nonce);
    parameters.extend_from_slice(&[0x02, 0x01, 0x10]);
    Ok(EncryptedKey {
        m_cipher_text: signed(&ciphertext),
        m_parameters: signed(&parameters),
        m_cipher: "AES/GCM/NoPadding".into(),
        m_token: algorithm.into(),
    })
}

fn decrypt(key: &[u8], encrypted: &EncryptedKey) -> BackupResult<Zeroizing<Vec<u8>>> {
    let parameters = unsigned(&encrypted.m_parameters);
    if encrypted.m_cipher != "AES/GCM/NoPadding"
        || parameters.len() != 19
        || parameters[..4] != [0x30, 0x11, 0x04, 0x0c]
        || parameters[16..] != [2, 1, 16]
    {
        return Err("Unsupported FreeOTP encryption parameters.".into());
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid encryption key.")?;
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&parameters[4..16]),
            Payload {
                msg: &unsigned(&encrypted.m_cipher_text),
                aad: encrypted.m_token.as_bytes(),
            },
        )
        .map_err(|_| "Incorrect password or damaged backup.")?;
    Ok(Zeroizing::new(plaintext))
}

fn password_key(
    password: &str,
    algorithm: &str,
    iterations: u32,
    salt: &[i8],
) -> BackupResult<Zeroizing<[u8; 32]>> {
    if salt.len() != 32 || !(1..=2_000_000).contains(&iterations) {
        return Err("Unsupported password derivation parameters.".into());
    }
    let mut key = Zeroizing::new([0; 32]);
    let salt = unsigned(salt);
    match algorithm {
        "PBKDF2withHmacSHA512" => pbkdf2::pbkdf2_hmac::<sha2::Sha512>(
            password.as_bytes(),
            &salt,
            iterations,
            key.as_mut(),
        ),
        "PBKDF2withHmacSHA1" => {
            pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), &salt, iterations, key.as_mut())
        }
        _ => return Err("Unsupported password derivation algorithm.".into()),
    }
    Ok(key)
}

pub fn export(accounts: &[Account], password: &str) -> BackupResult<Vec<u8>> {
    if password.is_empty() {
        return Err("Enter a backup password.".into());
    }
    if accounts.len() > 10_000 {
        return Err("Too many accounts to export.".into());
    }
    let master_key = Zeroizing::new(random_bytes::<32>()?);
    let salt = signed(&random_bytes::<32>()?);
    let algorithm = "PBKDF2withHmacSHA512";
    let derived_key = password_key(password, algorithm, ITERATIONS, &salt)?;
    let master = MasterKey {
        m_encrypted_key: encrypt(derived_key.as_ref(), master_key.as_ref(), "AES")?,
        m_algorithm: algorithm.into(),
        m_iterations: ITERATIONS,
        m_salt: salt,
    };
    let mut entries = BTreeMap::new();
    entries.insert("masterKey".into(), serde_json::to_string(&master)?);
    for account in accounts {
        account.validate()?;
        if account.name == "Steam" {
            return Err("FreeOTP interprets Steam accounts using a different OTP format; this account cannot be exported compatibly.".into());
        }
        if account.counter > i64::MAX as u64 || account.period > i32::MAX as u64 {
            return Err(
                "An account's counter or interval exceeds FreeOTP's supported range.".into(),
            );
        }
        let algorithm = match account.algorithm {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
        };
        let secret = Zeroizing::new(decode_secret(&account.secret)?);
        let encrypted = encrypt(master_key.as_ref(), &secret, &format!("Hmac{algorithm}"))?;
        let token = Token {
            algo: Some(algorithm.into()),
            issuer: Some(account.name.clone()),
            issuer_parameter: Some(account.name.clone()),
            label: Some(account.identity.clone()),
            period: Some(account.period),
            digits: Some(account.digits),
            kind: if account.kind == OtpKind::Totp {
                "TOTP"
            } else {
                "HOTP"
            }
            .into(),
            counter: Some(account.counter),
        };
        let id = glib::uuid_string_random().to_string();
        entries.insert(format!("{id}-token"), serde_json::to_string(&token)?);
        entries.insert(
            id,
            serde_json::json!({"key": serde_json::to_string(&encrypted)?}).to_string(),
        );
    }
    let bytes = java_map::encode(&entries)?;
    if bytes.len() > MAX_FILE_SIZE {
        return Err("The backup is too large.".into());
    }
    Ok(bytes)
}

pub fn import(bytes: &[u8], password: &str) -> BackupResult<Vec<Account>> {
    if bytes.len() > MAX_FILE_SIZE {
        return Err("The backup is too large.".into());
    }
    let entries = java_map::decode(bytes)?;
    let master: MasterKey = serde_json::from_str(
        entries
            .get("masterKey")
            .ok_or("The backup has no master key.")?,
    )
    .map_err(|_| "Invalid master key data.")?;
    let derived_key = password_key(
        password,
        &master.m_algorithm,
        master.m_iterations,
        &master.m_salt,
    )?;
    if master.m_encrypted_key.m_token != "AES" {
        return Err("Invalid master key algorithm.".into());
    }
    let master_key = decrypt(derived_key.as_ref(), &master.m_encrypted_key)?;
    let mut accounts = Vec::new();
    for (id, value) in &entries {
        if id == "masterKey" || id.ends_with("-token") {
            continue;
        }
        let wrapper: BTreeMap<String, String> =
            serde_json::from_str(value).map_err(|_| "Invalid encrypted account data.")?;
        let encrypted: EncryptedKey =
            serde_json::from_str(wrapper.get("key").ok_or("Missing account key.")?)
                .map_err(|_| "Invalid account key.")?;
        let token: Token = serde_json::from_str(
            entries
                .get(&format!("{id}-token"))
                .ok_or("Missing account details.")?,
        )
        .map_err(|_| "Invalid account details.")?;
        let algorithm_name = token.algo.as_deref().unwrap_or("SHA1").to_ascii_uppercase();
        let algorithm = match algorithm_name.as_str() {
            "SHA1" => Algorithm::Sha1,
            "SHA256" => Algorithm::Sha256,
            "SHA512" => Algorithm::Sha512,
            _ => return Err("This backup contains an unsupported OTP algorithm.".into()),
        };
        if encrypted.m_token.to_ascii_uppercase() != format!("HMAC{algorithm_name}") {
            return Err("Account algorithm does not match its encrypted key.".into());
        }
        let secret = decrypt(&master_key, &encrypted)?;
        let identity = token.label.unwrap_or_default();
        let name = token
            .issuer
            .or(token.issuer_parameter)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| {
                if identity.is_empty() {
                    "Account".into()
                } else {
                    identity.clone()
                }
            });
        if name == "Steam" {
            return Err("Steam's custom OTP format is not supported.".into());
        }
        let account = Account {
            name,
            identity,
            secret: BASE32_NOPAD.encode(&secret),
            algorithm,
            kind: match token.kind.as_str() {
                "TOTP" => OtpKind::Totp,
                "HOTP" => OtpKind::Hotp,
                _ => return Err("Unsupported OTP type.".into()),
            },
            digits: token.digits.unwrap_or(6),
            period: token.period.unwrap_or(30),
            counter: token.counter.unwrap_or(0),
        };
        account.validate()?;
        accounts.push(account);
    }
    if entries.keys().filter(|key| key.ends_with("-token")).count() != accounts.len() {
        return Err("The backup contains an account without a key.".into());
    }
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(kind: OtpKind) -> Account {
        Account {
            name: "Example 🔐".into(),
            identity: "alice@example.com".into(),
            secret: BASE32_NOPAD.encode(b"12345678901234567890"),
            kind,
            digits: 8,
            algorithm: Algorithm::Sha512,
            period: 60,
            counter: 42,
        }
    }

    #[test]
    fn encrypted_backup_preserves_settings_and_unicode() {
        let accounts = vec![account(OtpKind::Totp), account(OtpKind::Hotp)];
        let bytes = export(&accounts, "test password 🔑").unwrap();
        assert!(
            !bytes
                .windows(20)
                .any(|window| window == b"12345678901234567890")
        );
        let imported = import(&bytes, "test password 🔑").unwrap();
        for restored in &imported {
            let original = accounts
                .iter()
                .find(|account| account.kind == restored.kind)
                .unwrap();
            assert_eq!(
                serde_json::to_value(restored).unwrap(),
                serde_json::to_value(original).unwrap()
            );
        }
        assert!(import(&bytes, "wrong password").is_err());
        assert!(import(&bytes[..bytes.len() - 1], "test password 🔑").is_err());
    }

    #[test]
    fn rejects_tampered_ciphertext() {
        let bytes = export(&[account(OtpKind::Totp)], "test").unwrap();
        let mut entries = java_map::decode(&bytes).unwrap();
        let mut master: MasterKey = serde_json::from_str(&entries["masterKey"]).unwrap();
        master.m_encrypted_key.m_cipher_text[0] ^= 1;
        entries.insert("masterKey".into(), serde_json::to_string(&master).unwrap());
        assert!(import(&java_map::encode(&entries).unwrap(), "test").is_err());
    }
    #[test]
    fn imports_java_freeotp_fixture() {
        let accounts = import(
            include_bytes!("../tests/fixtures/freeotp-backup.xml"),
            "fixture password 🔑",
        )
        .unwrap();
        assert_eq!(accounts.len(), 2);
        for account in &accounts {
            assert_eq!(account.name, "Example 🔐");
            assert_eq!(account.identity, "alice@example.com");
            assert_eq!(account.algorithm, Algorithm::Sha1);
            assert_eq!(account.counter, 42);
            assert_eq!(account.hotp(0).unwrap(), "755224");
        }
        assert!(accounts.iter().any(|account| account.kind == OtpKind::Totp));
        assert!(accounts.iter().any(|account| account.kind == OtpKind::Hotp));
    }

    #[test]
    #[ignore = "requires a Java JDK"]
    fn java_can_decrypt_exported_backup() {
        use std::process::Command;
        let directory =
            std::env::temp_dir().join(format!("myotp-interop-{}", glib::uuid_string_random()));
        std::fs::create_dir(&directory).unwrap();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/FreeOtpBackup.java");
        assert!(
            Command::new("javac")
                .arg("-d")
                .arg(&directory)
                .arg(source)
                .status()
                .unwrap()
                .success()
        );
        let bytes = export(
            &[account(OtpKind::Totp), account(OtpKind::Hotp)],
            "fixture password 🔑",
        )
        .unwrap();
        let file = directory.join("backup.xml");
        std::fs::write(&file, bytes).unwrap();
        assert!(
            Command::new("java")
                .arg("-cp")
                .arg(&directory)
                .args(["FreeOtpBackup", "verify"])
                .arg(file)
                .status()
                .unwrap()
                .success()
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}
