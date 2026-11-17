use data_encoding::{BASE32, BASE32_NOPAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OtpKind {
    Totp,
    Hotp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub identity: String,
    pub secret: String,
    pub kind: OtpKind,
    pub digits: u32,
    pub algorithm: Algorithm,
    pub period: u64,
    pub counter: u64,
}

pub fn decode_secret(secret: &str) -> Result<Vec<u8>, &'static str> {
    let normalized: String = secret
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let encoding = if normalized.contains('=') {
        BASE32
    } else {
        BASE32_NOPAD
    };
    let decoded = encoding
        .decode(normalized.as_bytes())
        .map_err(|_| "Enter a valid Base32 secret (letters A–Z and digits 2–7).")?;
    if decoded.is_empty() {
        return Err("Enter the secret supplied by your service.");
    }
    Ok(decoded)
}

impl Account {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.name.trim().is_empty() {
            return Err("Enter a secret name.");
        }
        if !matches!(self.digits, 6 | 8) {
            return Err("Choose 6 or 8 digits.");
        }
        if self.kind == OtpKind::Totp && self.period == 0 {
            return Err("The interval must be at least 1 second.");
        }
        decode_secret(&self.secret)?;
        Ok(())
    }

    pub fn hotp(&self, counter: u64) -> Result<String, &'static str> {
        self.validate()?;
        let key = decode_secret(&self.secret)?;
        let message = counter.to_be_bytes();
        macro_rules! digest {
            ($hash:ty) => {{
                let mut mac = Hmac::<$hash>::new_from_slice(&key)
                    .map_err(|_| "Could not initialize the OTP algorithm.")?;
                mac.update(&message);
                mac.finalize().into_bytes().to_vec()
            }};
        }
        let digest = match self.algorithm {
            Algorithm::Sha1 => digest!(Sha1),
            Algorithm::Sha256 => digest!(Sha256),
            Algorithm::Sha512 => digest!(Sha512),
        };
        let offset = (digest[digest.len() - 1] & 0x0f) as usize;
        let binary =
            u32::from_be_bytes(digest[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
        Ok(format!(
            "{:0width$}",
            binary % 10_u32.pow(self.digits),
            width = self.digits as usize
        ))
    }

    pub fn totp(&self, unix_seconds: u64) -> Result<(String, u64), &'static str> {
        if self.period == 0 {
            return Err("The interval must be at least 1 second.");
        }
        Ok((
            self.hotp(unix_seconds / self.period)?,
            self.period - unix_seconds % self.period,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(secret: &[u8], algorithm: Algorithm, digits: u32) -> Account {
        Account {
            name: "Test".into(),
            identity: String::new(),
            secret: BASE32_NOPAD.encode(secret),
            kind: OtpKind::Totp,
            digits,
            algorithm,
            period: 30,
            counter: 0,
        }
    }

    #[test]
    fn rfc4226_hotp_vectors() {
        let account = account(b"12345678901234567890", Algorithm::Sha1, 6);
        for (counter, expected) in [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(&account.hotp(counter as u64).unwrap(), expected);
        }
    }

    #[test]
    fn rfc6238_totp_vectors_all_algorithms() {
        let accounts = [
            account(b"12345678901234567890", Algorithm::Sha1, 8),
            account(b"12345678901234567890123456789012", Algorithm::Sha256, 8),
            account(
                b"1234567890123456789012345678901234567890123456789012345678901234",
                Algorithm::Sha512,
                8,
            ),
        ];
        for (time, expected) in [
            (59, ["94287082", "46119246", "90693936"]),
            (1111111109, ["07081804", "68084774", "25091201"]),
            (1111111111, ["14050471", "67062674", "99943326"]),
            (1234567890, ["89005924", "91819424", "93441116"]),
            (2000000000, ["69279037", "90698825", "38618901"]),
            (20000000000, ["65353130", "77737706", "47863826"]),
        ] {
            for (account, expected) in accounts.iter().zip(expected) {
                assert_eq!(account.totp(time).unwrap().0, expected);
            }
        }
    }

    #[test]
    fn interval_boundaries_and_six_digit_padding() {
        let mut account = account(b"12345678901234567890", Algorithm::Sha1, 6);
        account.period = 60;
        assert_eq!(account.totp(59).unwrap(), (account.hotp(0).unwrap(), 1));
        assert_eq!(account.totp(60).unwrap(), (account.hotp(1).unwrap(), 60));
        account.period = 30;
        assert_eq!(account.totp(1111111109).unwrap().0, "081804");
        account.period = 0;
        assert!(account.totp(0).is_err());
    }

    #[test]
    fn base32_input_validation() {
        assert_eq!(decode_secret(" mzxw 6===\n").unwrap(), b"foo");
        assert_eq!(decode_secret("MZXW6").unwrap(), b"foo");
        for bad in ["", "   ", "ABC1", "MZXW6=", "otpauth://totp/example"] {
            assert!(decode_secret(bad).is_err());
        }
    }
}
