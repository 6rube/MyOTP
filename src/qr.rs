use std::collections::HashMap;

use percent_encoding::percent_decode_str;
use url::Url;

use crate::otp::{Account, Algorithm, OtpKind};

// Never include the original URI in errors: it contains the account's secret.
pub fn parse_account(uri: &str) -> Result<Account, &'static str> {
    let url = parse_url(uri)?;
    let kind = match url.host_str() {
        Some("totp") => OtpKind::Totp,
        Some("hotp") => OtpKind::Hotp,
        _ => return Err("Only TOTP and HOTP QR codes are supported."),
    };
    let parameters = parse_parameters(&url)?;
    let (name, identity) = parse_account_label(&url, &parameters)?;
    let secret = parameters
        .get("secret")
        .ok_or("The QR code has no secret.")?
        .clone();
    let algorithm = parse_algorithm(parameters.get("algorithm").map(String::as_str))?;
    let digits = match parameters.get("digits").map(String::as_str) {
        None | Some("6") => 6,
        Some("8") => 8,
        _ => return Err("Only 6-digit and 8-digit codes are supported."),
    };
    let period = match parameters.get("period") {
        Some(value) if kind == OtpKind::Totp => value
            .parse::<u64>()
            .ok()
            .filter(|value| (1..=86400).contains(value))
            .ok_or("The interval must be between 1 and 86400 seconds.")?,
        _ => 30,
    };
    let counter = if kind == OtpKind::Hotp {
        parameters
            .get("counter")
            .ok_or("The HOTP QR code has no starting counter.")?
            .parse::<u64>()
            .ok()
            .filter(|counter| *counter < u64::MAX)
            .ok_or("The HOTP starting counter is invalid.")?
    } else {
        0
    };
    let account = Account {
        name,
        identity,
        secret,
        kind,
        digits,
        algorithm,
        period,
        counter,
    };
    account.validate()?;
    Ok(account)
}

fn parse_url(uri: &str) -> Result<Url, &'static str> {
    let uri = uri.trim();
    if uri.starts_with("otpauth-migration:") {
        return Err(
            "Bulk authenticator exports are not supported. Scan an individual account QR code.",
        );
    }
    if uri.len() > 8192 || uri.chars().any(char::is_control) {
        return Err("This authenticator QR code is malformed.");
    }
    let bytes = uri.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        if *byte == b'%'
            && (i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit())
        {
            return Err("This authenticator QR code contains invalid URL encoding.");
        }
    }
    let url = Url::parse(uri).map_err(|_| "This is not an authenticator QR code.")?;
    if url.scheme() != "otpauth" {
        return Err(
            "This is not an authenticator QR code. Scan a QR code from your service's two-factor setup.",
        );
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err("This authenticator QR code is malformed.");
    }
    Ok(url)
}

fn parse_parameters(url: &Url) -> Result<HashMap<String, String>, &'static str> {
    // Validate UTF-8 before query_pairs can replace invalid characters.
    percent_decode_str(url.query().unwrap_or(""))
        .decode_utf8()
        .map_err(|_| "This authenticator QR code contains invalid text.")?;
    let mut parameters = HashMap::new();
    for (key, value) in url.query_pairs() {
        if parameters
            .insert(key.into_owned(), value.into_owned())
            .is_some()
        {
            return Err("This authenticator QR code has duplicate settings.");
        }
    }
    Ok(parameters)
}

fn parse_account_label(
    url: &Url,
    parameters: &HashMap<String, String>,
) -> Result<(String, String), &'static str> {
    let label = percent_decode_str(url.path().strip_prefix('/').unwrap_or(url.path()))
        .decode_utf8()
        .map_err(|_| "The account label contains invalid text.")?;
    let label = label.trim();
    if label.is_empty() {
        return Err("The QR code has no account name.");
    }
    let (label_issuer, identity) = match label.split_once(':') {
        Some((issuer, identity)) => (Some(issuer.trim()), identity.trim()),
        None => (None, label),
    };
    if identity.is_empty() || identity.contains(':') || label_issuer == Some("") {
        return Err("The QR code has an invalid account label.");
    }
    let issuer = parameters
        .get("issuer")
        .map(|issuer| issuer.trim())
        .filter(|issuer| !issuer.is_empty());
    if let (Some(label_issuer), Some(issuer)) = (label_issuer, issuer)
        && label_issuer != issuer
    {
        return Err("The issuer and account label in this QR code do not match.");
    }
    let name = issuer.or(label_issuer).unwrap_or(label).to_owned();
    Ok((name, identity.to_owned()))
}

fn parse_algorithm(value: Option<&str>) -> Result<Algorithm, &'static str> {
    match value
        .map(|value| value.to_ascii_uppercase().replace('-', ""))
        .as_deref()
    {
        None | Some("SHA1") => Ok(Algorithm::Sha1),
        Some("SHA256") => Ok(Algorithm::Sha256),
        Some("SHA512") => Ok(Algorithm::Sha512),
        _ => Err("The QR code uses an unsupported algorithm."),
    }
}

pub fn decode_frame(
    decoder: &mut quircs::Quirc,
    width: usize,
    height: usize,
    grayscale: &[u8],
) -> Option<Result<Account, &'static str>> {
    if width.checked_mul(height) != Some(grayscale.len()) || width == 0 || height == 0 {
        return Some(Err("The camera returned an invalid frame."));
    }
    let mut invalid = None;
    for code in decoder.identify(width, height, grayscale).flatten() {
        let Ok(decoded) = code.decode() else {
            continue;
        };
        let result = std::str::from_utf8(&decoded.payload)
            .map_err(|_| "This QR code does not contain valid text.")
            .and_then(parse_account);
        match result {
            Ok(account) => return Some(Ok(account)),
            Err(error) => invalid = Some(Err(error)),
        }
    }
    invalid
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn standard_totp_defaults_and_encoded_identity() {
        let account = parse_account(&format!(
            "otpauth://totp/Example%20Inc%3Aalice%2Bwork%40example.com?issuer=Example%20Inc&secret={SECRET}"
        )).unwrap();
        assert_eq!(account.name, "Example Inc");
        assert_eq!(account.identity, "alice+work@example.com");
        assert_eq!(account.kind, OtpKind::Totp);
        assert_eq!(account.algorithm, Algorithm::Sha1);
        assert_eq!(account.digits, 6);
        assert_eq!(account.period, 30);
        assert_eq!(account.totp(59).unwrap().0, "287082");
    }

    #[test]
    fn imports_hotp_and_custom_totp_settings() {
        let hotp = parse_account(&format!(
            "otpauth://hotp/Example:alice?secret={SECRET}&counter=42&digits=8&algorithm=SHA512"
        ))
        .unwrap();
        assert_eq!(hotp.kind, OtpKind::Hotp);
        assert_eq!(hotp.counter, 42);
        assert_eq!(hotp.digits, 8);
        assert_eq!(hotp.algorithm, Algorithm::Sha512);
        let totp = parse_account(&format!(
            "otpauth://totp/alice?secret={SECRET}&issuer=Example&algorithm=SHA256&period=60"
        ))
        .unwrap();
        assert_eq!(totp.name, "Example");
        assert_eq!(totp.identity, "alice");
        assert_eq!(totp.period, 60);
        assert_eq!(totp.algorithm, Algorithm::Sha256);
    }

    #[test]
    fn rejects_invalid_or_ambiguous_codes_without_echoing_secrets() {
        for uri in [
            "https://example.com/",
            "otpauth-migration://offline?data=test",
            "otpauth://totp/?secret=AAA",
            "otpauth://totp/alice",
            "otpauth://hotp/alice?secret=AAA",
            "otpauth://totp/alice?secret=invalid!",
            "otpauth://totp/alice?secret=AAA&secret=BBB",
            "otpauth://totp/%ZZ?secret=AAA",
            "otpauth://totp/%FF?secret=AAA",
            "otpauth://totp/a?secret=AAA&issuer=%FF",
        ] {
            assert!(
                parse_account(uri).is_err(),
                "unexpectedly accepted an invalid QR code"
            );
        }
        for extra in [
            "period=0",
            "period=86401",
            "digits=7",
            "algorithm=MD5",
            "issuer=Other",
        ] {
            let uri = format!("otpauth://totp/Example:alice?secret={SECRET}&{extra}");
            let error = parse_account(&uri).err().unwrap();
            assert!(!error.contains(SECRET));
        }
    }

    #[test]
    fn decodes_an_actual_qr_image_into_a_working_account() {
        let uri = format!("otpauth://totp/Example:alice?secret={SECRET}");
        let qr = qrcode::QrCode::new(uri.as_bytes()).unwrap();
        let scale = 5;
        let border = 4;
        let size = (qr.width() + border * 2) * scale;
        let mut pixels = vec![255; size * size];
        for y in 0..qr.width() {
            for x in 0..qr.width() {
                if qr[(x, y)] == qrcode::Color::Dark {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            pixels
                                [((y + border) * scale + dy) * size + (x + border) * scale + dx] =
                                0;
                        }
                    }
                }
            }
        }
        let mut decoder = quircs::Quirc::default();
        let account = decode_frame(&mut decoder, size, size, &pixels)
            .unwrap()
            .unwrap();
        assert_eq!(account.name, "Example");
        assert_eq!(account.identity, "alice");
        assert_eq!(account.totp(59).unwrap().0, "287082");
        assert!(decode_frame(&mut decoder, 64, 64, &[255; 4096]).is_none());
    }
}
