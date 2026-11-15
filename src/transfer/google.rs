use std::collections::{BTreeMap, HashMap};

use data_encoding::{BASE32_NOPAD, BASE64, BASE64_NOPAD};
use prost::Message;
use url::Url;

use crate::{
    backup::BackupResult,
    otp::{Account, Algorithm, OtpKind, decode_secret},
};

// Field numbers and enum values follow Aegis's Google Authenticator migration schema.
#[derive(Clone, PartialEq, Message)]
struct Payload {
    #[prost(message, repeated, tag = "1")]
    accounts: Vec<Parameters>,
    #[prost(int32, tag = "2")]
    version: i32,
    #[prost(int32, tag = "3")]
    batch_size: i32,
    #[prost(int32, tag = "4")]
    batch_index: i32,
    #[prost(int32, tag = "5")]
    batch_id: i32,
}

#[derive(Clone, PartialEq, Message)]
struct Parameters {
    #[prost(bytes = "vec", tag = "1")]
    secret: Vec<u8>,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    issuer: String,
    #[prost(int32, tag = "4")]
    algorithm: i32,
    #[prost(int32, tag = "5")]
    digits: i32,
    #[prost(int32, tag = "6")]
    kind: i32,
    #[prost(int64, tag = "7")]
    counter: i64,
}

pub fn export(accounts: &[Account]) -> BackupResult<Vec<u8>> {
    let batch_size = accounts.len().div_ceil(10);
    let mut random = [0; 4];
    getrandom::fill(&mut random).map_err(|_| "Could not generate a migration ID.")?;
    let batch_id = i32::from_le_bytes(random) & i32::MAX;
    let mut text = String::new();
    for (index, chunk) in accounts.chunks(10).enumerate() {
        let parameters = chunk.iter().map(|account| {
            if account.kind == OtpKind::Totp && account.period != 30 {
                return Err("Google migration only supports 30-second TOTP intervals. Use Aegis or FreeOTP for custom intervals.".into());
            }
            if account.identity.is_empty() {
                return Err("Google migration requires an identity. Use Aegis or FreeOTP for accounts without one.".into());
            }
            Ok(Parameters {
                secret: decode_secret(&account.secret)?,
                name: format!("{}:{}", account.name, account.identity),
                issuer: account.name.clone(),
                algorithm: match account.algorithm { Algorithm::Sha1 => 1, Algorithm::Sha256 => 2, Algorithm::Sha512 => 3 },
                digits: if account.digits == 6 { 1 } else { 2 },
                kind: if account.kind == OtpKind::Hotp { 1 } else { 2 },
                counter: if account.kind == OtpKind::Hotp { account.counter.try_into().map_err(|_| "The HOTP counter is too large for Google migration.")? } else { 0 },
            })
        }).collect::<BackupResult<Vec<_>>>()?;
        let payload = Payload {
            accounts: parameters,
            version: 1,
            batch_size: batch_size as i32,
            batch_index: index as i32,
            batch_id,
        };
        let mut url = Url::parse("otpauth-migration://offline")?;
        url.query_pairs_mut()
            .append_pair("data", &BASE64.encode(&payload.encode_to_vec()));
        text.push_str(url.as_str());
        text.push('\n');
    }
    Ok(text.into_bytes())
}

pub fn import(bytes: &[u8]) -> BackupResult<Vec<Account>> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| "Migration files must contain UTF-8 text.")?;
    let mut batches: HashMap<i32, BTreeMap<i32, Payload>> = HashMap::new();
    let mut order = Vec::new();
    let mut count = 0;
    for line in text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        let payload = parse_uri(line.trim())?;
        count += payload.accounts.len();
        if count > 10_000 {
            return Err("A migration can contain at most 10,000 accounts.".into());
        }
        if !batches.contains_key(&payload.batch_id) {
            order.push(payload.batch_id);
        }
        let parts = batches.entry(payload.batch_id).or_default();
        if parts
            .values()
            .any(|part| part.batch_size != payload.batch_size)
        {
            return Err("Migration parts disagree about the batch size.".into());
        }
        if let Some(previous) = parts.get(&payload.batch_index) {
            if previous != &payload {
                return Err("Conflicting migration parts have the same index.".into());
            }
        } else {
            parts.insert(payload.batch_index, payload);
        }
    }
    let mut accounts = Vec::new();
    for id in order {
        let parts = batches.remove(&id).ok_or("Missing migration batch.")?;
        let size = parts
            .values()
            .next()
            .ok_or("Empty migration batch.")?
            .batch_size;
        if parts.len() != size as usize {
            return Err("This migration is incomplete. Include every QR code's URI, one per line, before importing.".into());
        }
        for part in parts.into_values() {
            for parameters in part.accounts {
                accounts.push(parameters.into_account()?);
            }
        }
    }
    Ok(accounts)
}

fn parse_uri(uri: &str) -> BackupResult<Payload> {
    let url = Url::parse(uri).map_err(|_| "Invalid Google migration URI.")?;
    if url.scheme() != "otpauth-migration"
        || url.host_str() != Some("offline")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
    {
        return Err("Expected an otpauth-migration://offline URI.".into());
    }
    let data: Vec<_> = url.query_pairs().filter(|(key, _)| key == "data").collect();
    if data.len() != 1 {
        return Err("Migration URI must contain exactly one data parameter.".into());
    }
    let encoded = data[0].1.as_bytes();
    let bytes = BASE64
        .decode(encoded)
        .or_else(|_| BASE64_NOPAD.decode(encoded))
        .map_err(|_| "Invalid migration Base64 data.")?;
    let payload =
        Payload::decode(bytes.as_slice()).map_err(|_| "Invalid migration Protobuf data.")?;
    if payload.version != 1 {
        return Err("Unsupported Google migration version.".into());
    }
    if !(1..=10_000).contains(&payload.batch_size)
        || !(0..payload.batch_size).contains(&payload.batch_index)
        || payload.accounts.is_empty()
    {
        return Err("Invalid Google migration batch metadata.".into());
    }
    Ok(payload)
}

impl Parameters {
    fn into_account(self) -> BackupResult<Account> {
        let kind = match self.kind {
            1 => OtpKind::Hotp,
            2 => OtpKind::Totp,
            _ => return Err("Unsupported Google migration OTP type.".into()),
        };
        let algorithm = match self.algorithm {
            1 => Algorithm::Sha1,
            2 => Algorithm::Sha256,
            3 => Algorithm::Sha512,
            _ => return Err("Unsupported Google migration algorithm.".into()),
        };
        let identity = if self.issuer.is_empty() {
            self.name.clone()
        } else {
            self.name
                .strip_prefix(&format!("{}:", self.issuer))
                .unwrap_or(&self.name)
                .to_owned()
        };
        let account = Account {
            name: if self.issuer.is_empty() {
                self.name
            } else {
                self.issuer
            },
            identity,
            secret: BASE32_NOPAD.encode(&self.secret),
            kind,
            algorithm,
            digits: match self.digits {
                1 => 6,
                2 => 8,
                _ => return Err("Unsupported Google migration digit count.".into()),
            },
            period: 30,
            counter: self
                .counter
                .try_into()
                .map_err(|_| "Invalid negative HOTP counter.")?,
        };
        account.validate()?;
        Ok(account)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account {
            name: "Example München".into(),
            identity: "alice:work@example.com".into(),
            secret: BASE32_NOPAD.encode(b"12345678901234567890"),
            kind: OtpKind::Hotp,
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
            counter: 1,
        }
    }

    fn uri(payload: Payload) -> String {
        let mut url = Url::parse("otpauth-migration://offline").unwrap();
        url.query_pairs_mut()
            .append_pair("data", &BASE64.encode(&payload.encode_to_vec()));
        url.into()
    }

    #[test]
    fn imports_independent_wire_fixture() {
        // One HOTP entry: RFC 4226 key, name alice, issuer Example, SHA1/6 digits/counter 1.
        let wire = b"\x0a\x2e\x0a\x14\x31\x32\x33\x34\x35\x36\x37\x38\x39\x30\x31\x32\x33\x34\x35\x36\x37\x38\x39\x30\x12\x05alice\x1a\x07Example\x20\x01\x28\x01\x30\x01\x38\x01\x10\x01\x18\x01\x20\x00\x28\x01";
        let mut url = Url::parse("otpauth-migration://offline").unwrap();
        url.query_pairs_mut()
            .append_pair("data", &BASE64.encode(wire));
        let restored = import(url.as_str().as_bytes()).unwrap();
        assert_eq!(restored[0].name, "Example");
        assert_eq!(restored[0].identity, "alice");
        assert_eq!(restored[0].hotp(restored[0].counter).unwrap(), "287082");
    }

    #[test]
    fn round_trip_multiple_parts_and_preserve_counters() {
        let mut accounts = vec![account(); 21];
        accounts[0].kind = OtpKind::Totp;
        accounts[0].counter = 0;
        accounts[0].algorithm = Algorithm::Sha512;
        accounts[0].digits = 8;
        let text = String::from_utf8(export(&accounts).unwrap()).unwrap();
        assert_eq!(text.lines().count(), 3);
        let reversed = text.lines().rev().collect::<Vec<_>>().join("\n");
        let restored = import(reversed.as_bytes()).unwrap();
        assert_eq!(
            serde_json::to_value(&accounts).unwrap(),
            serde_json::to_value(restored).unwrap()
        );
        let repeated = format!("{text}{text}");
        assert_eq!(import(repeated.as_bytes()).unwrap().len(), 21);
        assert!(import(text.lines().next().unwrap().as_bytes()).is_err());
    }

    #[test]
    fn rejects_lossy_exports_and_bad_settings() {
        let mut input = account();
        input.kind = OtpKind::Totp;
        input.period = 60;
        assert!(export(&[input.clone()]).is_err());
        input.kind = OtpKind::Hotp;
        input.counter = u64::MAX;
        assert!(export(&[input]).is_err());
        let text = String::from_utf8(export(&[account()]).unwrap()).unwrap();
        let original = parse_uri(text.trim()).unwrap();
        for field in ["algorithm", "digits", "kind", "counter", "version", "index"] {
            let mut invalid = original.clone();
            match field {
                "algorithm" => invalid.accounts[0].algorithm = 4,
                "digits" => invalid.accounts[0].digits = 0,
                "kind" => invalid.accounts[0].kind = 0,
                "counter" => invalid.accounts[0].counter = -1,
                "version" => invalid.version = 2,
                "index" => invalid.batch_index = 1,
                _ => unreachable!(),
            }
            assert!(import(uri(invalid).as_bytes()).is_err());
        }
        for invalid in [
            "otpauth-migration://offline?data=invalid",
            "otpauth-migration://offline?data=AA==&data=AA==",
            "otpauth-migration://offline?data=Cv8=",
        ] {
            assert!(import(invalid.as_bytes()).is_err());
        }
    }
}
