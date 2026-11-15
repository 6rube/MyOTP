use std::{collections::HashMap, error::Error};

use secret_service::{EncryptionType, SecretService};

use crate::otp::{Account, Algorithm, OtpKind};

const APPLICATION: &str = "my-otp-client";
const FORMAT: &str = "myotp-json-v1";
// Keep deletion and HOTP counter updates from racing within this application.
static ACCOUNT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone)]
pub struct AccountSummary {
    pub id: String,
    pub name: String,
    pub identity: String,
}

pub enum RevealedToken {
    Totp(Account),
    Hotp { code: String },
}

pub async fn list_accounts() -> Result<Vec<AccountSummary>, Box<dyn Error>> {
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let results = service
        .search_items(HashMap::from([("application", APPLICATION)]))
        .await?;
    let mut accounts = Vec::new();
    for item in results.unlocked.iter().chain(results.locked.iter()) {
        let attributes = item.get_attributes().await?;
        if let Some(id) = attributes.get("account_id") {
            accounts.push(AccountSummary {
                id: id.clone(),
                name: attributes.get("name").unwrap_or(id).clone(),
                identity: attributes.get("identity").cloned().unwrap_or_default(),
            });
        }
    }
    accounts.sort_by(|left, right| {
        (&left.name, &left.identity, &left.id).cmp(&(&right.name, &right.identity, &right.id))
    });
    accounts.dedup_by(|left, right| left.id == right.id);
    Ok(accounts)
}

pub async fn write_account(account: &Account) -> Result<(), Box<dyn Error>> {
    account.validate()?;
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let collection = service.get_default_collection().await?;
    collection.unlock().await?;
    let id = glib::uuid_string_random();
    let payload = serde_json::to_vec(account)?;
    collection
        .create_item(
            &format!("OTP - {} ({})", account.name, account.identity),
            HashMap::from([
                ("application", APPLICATION),
                ("account_id", id.as_str()),
                ("name", account.name.as_str()),
                ("identity", account.identity.as_str()),
                ("format", FORMAT),
            ]),
            &payload,
            false,
            "application/json",
        )
        .await?;
    Ok(())
}

fn decode_account(
    payload: &[u8],
    attributes: &HashMap<String, String>,
) -> Result<Account, Box<dyn Error>> {
    let account = if attributes.get("format").map(String::as_str) == Some(FORMAT) {
        serde_json::from_slice(payload).map_err(|_| "Saved account data is invalid.")?
    } else {
        // Older accounts stored only the Base32 secret.
        Account {
            name: attributes
                .get("account_id")
                .cloned()
                .unwrap_or_else(|| "Account".into()),
            identity: String::new(),
            secret: String::from_utf8(payload.to_vec())
                .map_err(|_| "Saved secret is not valid text.")?,
            kind: OtpKind::Totp,
            digits: 6,
            algorithm: Algorithm::Sha1,
            period: 30,
            counter: 0,
        }
    };
    account.validate()?;
    Ok(account)
}

pub async fn reveal_token(account_id: &str) -> Result<RevealedToken, Box<dyn Error>> {
    let _guard = ACCOUNT_LOCK.lock().await;
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let results = service
        .search_items(HashMap::from([
            ("application", APPLICATION),
            ("account_id", account_id),
        ]))
        .await?;
    let item = results
        .unlocked
        .first()
        .or_else(|| results.locked.first())
        .ok_or("Account not found.")?;
    item.unlock().await?;
    let attributes = item.get_attributes().await?;
    let mut account = decode_account(&item.get_secret().await?, &attributes)?;
    match account.kind {
        OtpKind::Totp => Ok(RevealedToken::Totp(account)),
        OtpKind::Hotp => {
            let counter = account.counter;
            let code = account.hotp(counter)?;
            account.counter = counter
                .checked_add(1)
                .ok_or("The HOTP counter is exhausted.")?;
            // Persist before revealing, so reopening cannot reuse this counter.
            item.set_secret(&serde_json::to_vec(&account)?, "application/json")
                .await?;
            Ok(RevealedToken::Hotp { code })
        }
    }
}

pub async fn delete_account(account_id: &str) -> Result<(), Box<dyn Error>> {
    let _guard = ACCOUNT_LOCK.lock().await;
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let results = service
        .search_items(HashMap::from([
            ("application", APPLICATION),
            ("account_id", account_id),
        ]))
        .await?;
    for item in results.unlocked.iter().chain(results.locked.iter()) {
        item.unlock().await?;
        item.delete().await?;
    }
    Ok(())
}

pub async fn export_accounts() -> Result<Vec<Account>, Box<dyn Error>> {
    let _guard = ACCOUNT_LOCK.lock().await;
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let results = service
        .search_items(HashMap::from([("application", APPLICATION)]))
        .await?;
    let mut accounts = Vec::new();
    for item in results.unlocked.iter().chain(results.locked.iter()) {
        item.unlock().await?;
        let attributes = item.get_attributes().await?;
        accounts.push(decode_account(&item.get_secret().await?, &attributes)?);
    }
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_secrets_use_standard_totp_defaults() {
        let attrs = HashMap::from([("account_id".into(), "Old account".into())]);
        let account = decode_account(b"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", &attrs).unwrap();
        assert_eq!(account.name, "Old account");
        assert_eq!(account.kind, OtpKind::Totp);
        assert_eq!(account.digits, 6);
        assert_eq!(account.period, 30);
        assert_eq!(account.algorithm, Algorithm::Sha1);
        assert_eq!(account.totp(59).unwrap().0, "287082");
    }

    #[test]
    fn stored_settings_round_trip() {
        let account = Account {
            name: "Example".into(),
            identity: "alice@example.com".into(),
            secret: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(),
            kind: OtpKind::Hotp,
            digits: 8,
            algorithm: Algorithm::Sha512,
            period: 60,
            counter: u64::MAX - 1,
        };
        let attrs = HashMap::from([("format".into(), FORMAT.into())]);
        let restored = decode_account(&serde_json::to_vec(&account).unwrap(), &attrs).unwrap();
        assert_eq!(restored.name, account.name);
        assert_eq!(restored.identity, account.identity);
        assert_eq!(restored.kind, account.kind);
        assert_eq!(restored.digits, account.digits);
        assert_eq!(restored.algorithm, account.algorithm);
        assert_eq!(restored.period, account.period);
        assert_eq!(restored.counter, account.counter);
        assert_eq!(restored.secret, account.secret);
        assert!(decode_account(b"invalid json", &attrs).is_err());
    }
}
