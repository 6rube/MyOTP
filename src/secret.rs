use std::{collections::HashMap, error::Error};

use secret_service::{EncryptionType, SecretService};

use crate::otp::{Account, Algorithm, OtpKind};

const APPLICATION: &str = "my-otp-client";
const FORMAT: &str = "myotp-json-v1";
// Serialize edits, deletion, and HOTP counter updates within this application.
static ACCOUNT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone)]
pub struct AccountSummary {
    pub id: String,
    pub name: String,
    pub identity: String,
    pub icon: String,
}

pub enum RevealedToken {
    Totp(Account),
    Hotp { code: String },
}

pub async fn list_accounts() -> Result<Vec<AccountSummary>, Box<dyn Error>> {
    let _guard = ACCOUNT_LOCK.lock().await;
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
                icon: crate::icons::normalize(
                    attributes
                        .get("icon")
                        .map(String::as_str)
                        .unwrap_or_default(),
                )
                .into(),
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
    write_account_with_icon(account, crate::icons::DEFAULT).await
}

pub async fn write_account_with_icon(account: &Account, icon: &str) -> Result<(), Box<dyn Error>> {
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
                ("icon", crate::icons::normalize(icon)),
            ]),
            &payload,
            false,
            "application/json",
        )
        .await?;
    Ok(())
}

pub async fn read_account(account_id: &str) -> Result<Account, Box<dyn Error>> {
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
    decode_account(&item.get_secret().await?, &item.get_attributes().await?)
}

fn merge_edit(
    original: &Account,
    current: &Account,
    edited: &Account,
) -> Result<Account, &'static str> {
    let mut expected = original.clone();
    expected.counter = current.counter;
    if &expected != current
        || (original.counter != current.counter && edited.counter != original.counter)
    {
        return Err(
            "This account changed while you were editing it. Close and reopen the editor to load its latest settings.",
        );
    }
    let mut updated = edited.clone();
    if edited.counter == original.counter {
        updated.counter = current.counter;
    }
    updated.validate()?;
    Ok(updated)
}

pub async fn update_account(
    account_id: &str,
    original: &Account,
    edited: &Account,
    icon: &str,
) -> Result<(), Box<dyn Error>> {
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
    let mut attributes = item.get_attributes().await?;
    let old_payload = item.get_secret().await?;
    let current = decode_account(&old_payload, &attributes)?;
    let updated = merge_edit(original, &current, edited)?;
    attributes.insert("name".into(), updated.name.clone());
    attributes.insert("identity".into(), updated.identity.clone());
    attributes.insert("icon".into(), crate::icons::normalize(icon).into());
    attributes.insert("format".into(), FORMAT.into());
    item.set_secret(&serde_json::to_vec(&updated)?, "application/json")
        .await?;
    if let Err(error) = item
        .set_attributes(
            attributes
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect(),
        )
        .await
    {
        // Restore the old payload if the searchable metadata could not be saved.
        if item
            .set_secret(&old_payload, "application/json")
            .await
            .is_err()
        {
            return Err(
                "The account was partly saved. Close and reopen the editor to check its settings."
                    .into(),
            );
        }
        return Err(error.into());
    }
    // The label is cosmetic in keyring managers; all application data is saved above.
    let _ = item
        .set_label(&format!("OTP - {} ({})", updated.name, updated.identity))
        .await;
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

    fn saved_account() -> Account {
        Account {
            name: "Example".into(),
            identity: "alice@example.com".into(),
            secret: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(),
            kind: OtpKind::Hotp,
            digits: 6,
            algorithm: Algorithm::Sha1,
            period: 30,
            counter: 10,
        }
    }

    #[test]
    fn editing_details_preserves_secret_and_latest_hotp_counter() {
        let original = saved_account();
        let mut current = original.clone();
        current.counter += 1;
        let mut edited = original.clone();
        edited.name = "Renamed".into();
        edited.identity = "new@example.com".into();
        let updated = merge_edit(&original, &current, &edited).unwrap();
        assert_eq!(updated.name, edited.name);
        assert_eq!(updated.identity, edited.identity);
        assert_eq!(updated.secret, original.secret);
        assert_eq!(updated.counter, 11);
        assert_eq!(updated.hotp(updated.counter), current.hotp(current.counter));
    }

    #[test]
    fn edits_allow_otp_settings_and_explicit_counter_changes() {
        let original = saved_account();
        let mut edited = original.clone();
        edited.counter = 42;
        edited.algorithm = Algorithm::Sha512;
        edited.digits = 8;
        edited.period = 60;
        edited.secret = "MZXW6".into();
        assert!(merge_edit(&original, &original, &edited).unwrap() == edited);
        edited.kind = OtpKind::Totp;
        assert!(merge_edit(&original, &original, &edited).unwrap() == edited);
        edited.secret = "invalid!".into();
        assert!(merge_edit(&original, &original, &edited).is_err());
    }

    #[test]
    fn conflicting_edits_do_not_overwrite_newer_settings_or_counters() {
        let original = saved_account();
        let mut current = original.clone();
        let mut edited = original.clone();
        current.counter += 1;
        edited.counter = 5;
        assert!(merge_edit(&original, &current, &edited).is_err());
        current = original.clone();
        current.name = "Changed elsewhere".into();
        assert!(merge_edit(&original, &current, &edited).is_err());
    }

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
