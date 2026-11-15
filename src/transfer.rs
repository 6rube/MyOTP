use data_encoding::BASE32_NOPAD;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    backup::{self, BackupResult},
    otp::{Account, Algorithm, OtpKind, decode_secret},
    qr,
};

mod google;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    FreeOtp,
    Aegis,
    OtpAuth,
    Google,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::FreeOtp, Self::Aegis, Self::Google, Self::OtpAuth];

    pub fn label(self) -> &'static str {
        match self {
            Self::FreeOtp => "FreeOTP Android 2.x (encrypted)",
            Self::Aegis => "Aegis JSON (unencrypted)",
            Self::OtpAuth => "otpauth:// text (unencrypted)",
            Self::Google => "Google migration text (unencrypted)",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::FreeOtp => "xml",
            Self::Aegis => "json",
            Self::OtpAuth | Self::Google => "txt",
        }
    }

    pub fn encrypted(self) -> bool {
        self == Self::FreeOtp
    }

    pub fn export(self, accounts: &[Account], password: &str) -> BackupResult<Vec<u8>> {
        if accounts.len() > 10_000 {
            return Err("A backup can contain at most 10,000 accounts.".into());
        }
        for account in accounts {
            account.validate()?;
        }
        let bytes = match self {
            Self::FreeOtp => backup::export(accounts, password)?,
            Self::Aegis => export_aegis(accounts)?,
            Self::Google => google::export(accounts)?,
            Self::OtpAuth => {
                let mut text = String::new();
                for account in accounts {
                    text.push_str(&account_uri(account)?);
                    text.push('\n');
                }
                text.into_bytes()
            }
        };
        if bytes.len() > backup::MAX_FILE_SIZE {
            return Err("The backup exceeds the 16 MiB size limit.".into());
        }
        Ok(bytes)
    }

    pub fn import(self, bytes: &[u8], password: &str) -> BackupResult<Vec<Account>> {
        if bytes.len() > backup::MAX_FILE_SIZE {
            return Err("The backup exceeds the 16 MiB size limit.".into());
        }
        let accounts = match self {
            Self::FreeOtp => backup::import(bytes, password)?,
            Self::Aegis => import_aegis(bytes)?,
            Self::Google => google::import(bytes)?,
            Self::OtpAuth => std::str::from_utf8(bytes)
                .map_err(|_| "The URI file must contain UTF-8 text.")?
                .trim_start_matches('\u{feff}')
                .lines()
                .enumerate()
                .filter(|(_, line)| !line.trim().is_empty())
                .map(|(index, line)| {
                    qr::parse_account(line)
                        .map_err(|error| format!("Line {}: {error}", index + 1).into())
                })
                .collect::<BackupResult<Vec<_>>>()?,
        };
        if accounts.len() > 10_000 {
            return Err("A backup can contain at most 10,000 accounts.".into());
        }
        for account in &accounts {
            account.validate()?;
        }
        Ok(accounts)
    }
}

fn algorithm_name(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Sha1 => "SHA1",
        Algorithm::Sha256 => "SHA256",
        Algorithm::Sha512 => "SHA512",
    }
}

#[derive(Serialize, Deserialize)]
struct AegisInfo {
    secret: String,
    algo: String,
    digits: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    period: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    counter: Option<u64>,
}

#[derive(Deserialize)]
struct AegisEntry {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    #[serde(default)]
    issuer: String,
    info: AegisInfo,
}

#[derive(Deserialize)]
struct AegisDatabase {
    version: u32,
    entries: Vec<AegisEntry>,
}

#[derive(Deserialize)]
struct AegisVault {
    version: u32,
    db: serde_json::Value,
}

fn export_aegis(accounts: &[Account]) -> BackupResult<Vec<u8>> {
    let entries = accounts
        .iter()
        .map(|account| {
            let info = AegisInfo {
                secret: BASE32_NOPAD.encode(&decode_secret(&account.secret)?),
                algo: algorithm_name(account.algorithm).to_owned(),
                digits: account.digits,
                period: (account.kind == OtpKind::Totp).then_some(account.period),
                counter: (account.kind == OtpKind::Hotp).then_some(account.counter),
            };
            Ok(json!({
                "type": if account.kind == OtpKind::Totp { "totp" } else { "hotp" },
                "uuid": glib::uuid_string_random().as_str(),
                "name": account.identity, "issuer": account.name,
                "note": "", "favorite": false, "icon": null,
                "icon_mime": null, "icon_hash": null, "info": info, "groups": []
            }))
        })
        .collect::<BackupResult<Vec<_>>>()?;
    Ok(serde_json::to_vec_pretty(&json!({
        "version": 1, "header": {"slots": null, "params": null},
        "db": {"version": 3, "entries": entries, "groups": []}
    }))?)
}

fn import_aegis(bytes: &[u8]) -> BackupResult<Vec<Account>> {
    // Parser diagnostics can include secret values, so only show fixed messages.
    let vault: AegisVault =
        serde_json::from_slice(bytes).map_err(|_| "Invalid Aegis JSON backup.")?;
    if vault.version != 1 {
        return Err("Unsupported Aegis vault version.".into());
    }
    if vault.db.is_string() {
        return Err(
            "This Aegis backup is encrypted. Export an unencrypted JSON file from Aegis first."
                .into(),
        );
    }
    let db: AegisDatabase =
        serde_json::from_value(vault.db).map_err(|_| "Invalid Aegis account data.")?;
    if !(1..=3).contains(&db.version) {
        return Err("Unsupported Aegis database version.".into());
    }
    db.entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            let result = (|| -> BackupResult<Account> {
                let kind = match entry.kind.as_str() {
                    "totp" => OtpKind::Totp,
                    "hotp" => OtpKind::Hotp,
                    _ => return Err("Only TOTP and HOTP accounts are supported.".into()),
                };
                let algorithm = match entry.info.algo.to_ascii_uppercase().as_str() {
                    "SHA1" => Algorithm::Sha1,
                    "SHA256" => Algorithm::Sha256,
                    "SHA512" => Algorithm::Sha512,
                    _ => return Err("Unsupported OTP algorithm.".into()),
                };
                let account = Account {
                    name: if entry.issuer.trim().is_empty() {
                        entry.name.clone()
                    } else {
                        entry.issuer
                    },
                    identity: entry.name,
                    secret: entry.info.secret,
                    kind,
                    algorithm,
                    digits: entry.info.digits,
                    period: if kind == OtpKind::Totp {
                        entry.info.period.ok_or("Missing TOTP interval.")?
                    } else {
                        30
                    },
                    counter: if kind == OtpKind::Hotp {
                        entry.info.counter.ok_or("Missing HOTP counter.")?
                    } else {
                        0
                    },
                };
                account.validate()?;
                Ok(account)
            })();
            result.map_err(|error| format!("Aegis entry {}: {error}", index + 1).into())
        })
        .collect()
}

fn account_uri(account: &Account) -> BackupResult<String> {
    if account.identity.trim().is_empty()
        || account.name.contains(':')
        || account.identity.contains(':')
        || account.name.trim() != account.name
        || account.identity.trim() != account.identity
    {
        return Err("URI export requires an identity and labels without colons or surrounding whitespace. Use Aegis or FreeOTP to preserve these accounts.".into());
    }
    let mut url = url::Url::parse(if account.kind == OtpKind::Totp {
        "otpauth://totp/"
    } else {
        "otpauth://hotp/"
    })?;
    url.path_segments_mut()
        .map_err(|_| "Could not encode account label.")?
        .clear()
        .push(&format!("{}:{}", account.name, account.identity));
    url.query_pairs_mut()
        .append_pair(
            "secret",
            &BASE32_NOPAD.encode(&decode_secret(&account.secret)?),
        )
        .append_pair("issuer", &account.name)
        .append_pair("algorithm", algorithm_name(account.algorithm))
        .append_pair("digits", &account.digits.to_string())
        .append_pair(
            if account.kind == OtpKind::Totp {
                "period"
            } else {
                "counter"
            },
            &if account.kind == OtpKind::Totp {
                account.period
            } else {
                account.counter
            }
            .to_string(),
        );
    qr::parse_account(url.as_str())?;
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accounts() -> Vec<Account> {
        vec![
            Account {
                name: "Example / München %".into(),
                identity: "alice+otp@example.com".into(),
                secret: BASE32_NOPAD.encode(b"12345678901234567890"),
                kind: OtpKind::Totp,
                digits: 8,
                algorithm: Algorithm::Sha256,
                period: 60,
                counter: 0,
            },
            Account {
                name: "Other".into(),
                identity: "Bob".into(),
                secret: BASE32_NOPAD.encode(b"12345678901234567890"),
                kind: OtpKind::Hotp,
                digits: 6,
                algorithm: Algorithm::Sha1,
                period: 30,
                counter: 42,
            },
        ]
    }

    #[test]
    fn preserves_labels_settings_and_codes_in_both_formats() {
        let originals = accounts();
        for format in [Format::Aegis, Format::OtpAuth] {
            let bytes = format.export(&originals, "").unwrap();
            let imported = format.import(&bytes, "").unwrap();
            assert_eq!(imported.len(), 2);
            for (original, restored) in originals.iter().zip(&imported) {
                assert_eq!(
                    serde_json::to_value(original).unwrap(),
                    serde_json::to_value(restored).unwrap()
                );
                assert_eq!(original.hotp(42).unwrap(), restored.hotp(42).unwrap());
            }
        }
    }

    #[test]
    fn imports_documented_aegis_structure_and_rfc_code() {
        let fixture = br#"{
            "version":1,"header":{"slots":null,"params":null},
            "db":{"version":1,"entries":[{
                "type":"hotp","uuid":"22aa45f5-cb08-4dc5-b8d4-2ff44658a280",
                "name":"alice","issuer":"Example","icon":null,
                "info":{"secret":"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ","algo":"SHA1","digits":6,"counter":1}
            }]}
        }"#;
        let imported = Format::Aegis.import(fixture, "").unwrap();
        assert_eq!(imported[0].name, "Example");
        assert_eq!(imported[0].hotp(imported[0].counter).unwrap(), "287082");
    }

    #[test]
    fn rejects_encryption_unsupported_types_and_missing_settings() {
        let error = Format::Aegis
            .import(br#"{"version":1,"db":"ciphertext"}"#, "")
            .err()
            .unwrap();
        assert!(error.to_string().contains("encrypted"));
        let bytes = Format::Aegis.export(&accounts(), "").unwrap();
        let source: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for (field, value) in [
            ("type", json!("steam")),
            ("type", json!("secret-do-not-display")),
        ] {
            let mut invalid = source.clone();
            invalid["db"]["entries"][1][field] = value;
            let error = Format::Aegis
                .import(&serde_json::to_vec(&invalid).unwrap(), "")
                .err()
                .unwrap()
                .to_string();
            assert!(!error.contains("secret-do-not-display"));
        }
        let mut invalid = source.clone();
        invalid["db"]["entries"][1]["info"]
            .as_object_mut()
            .unwrap()
            .remove("counter");
        assert!(
            Format::Aegis
                .import(&serde_json::to_vec(&invalid).unwrap(), "")
                .is_err()
        );
        let mut invalid = source;
        invalid["db"]["entries"][0]["info"]["digits"] = json!(7);
        assert!(
            Format::Aegis
                .import(&serde_json::to_vec(&invalid).unwrap(), "")
                .is_err()
        );
    }

    #[test]
    fn uri_import_handles_blank_lines_bom_and_rejects_partial_files() {
        let uri = account_uri(&accounts()[0]).unwrap();
        let text = format!("\u{feff}\r\n{uri}\r\n\r\n");
        assert_eq!(
            Format::OtpAuth.import(text.as_bytes(), "").unwrap().len(),
            1
        );
        let text = format!("{uri}\nnot-a-uri\n");
        let error = Format::OtpAuth
            .import(text.as_bytes(), "")
            .err()
            .unwrap()
            .to_string();
        assert!(error.starts_with("Line 2:"));
        assert!(!error.contains(&accounts()[0].secret));
    }

    #[test]
    fn uri_export_refuses_lossy_labels_while_aegis_preserves_them() {
        for identity in ["", "alice:work", " alice "] {
            let mut original = accounts();
            original[0].identity = identity.into();
            assert!(Format::OtpAuth.export(&original, "").is_err());
            let bytes = Format::Aegis.export(&original, "").unwrap();
            assert_eq!(
                Format::Aegis.import(&bytes, "").unwrap()[0].identity,
                identity
            );
        }
    }

    #[test]
    fn enforces_file_size_limit() {
        let oversized = vec![b' '; backup::MAX_FILE_SIZE + 1];
        for format in Format::ALL {
            assert!(format.import(&oversized, "").is_err());
        }
    }
}
