pub async fn read_secret(
    account_id: &str,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let ss = SecretService::connect(EncryptionType::Dh).await?;

    let results = ss
        .search_items(HashMap::from([
            ("application", "my-otp-client"),
            ("account_id", account_id),
        ]))
        .await?;

    let item = if let Some(item) = results.unlocked.first() {
        item
    } else {
        let item = results.locked.first().ok_or("Secret not found")?;
        item.unlock().await?;
        item
    };

    Ok(item.get_secret().await?)
}

pub async fn write_secret(
    account_id: &str,
    secret: &[u8],
) -> Result<(), Box<dyn Error>> {
    let ss = SecretService::connect(EncryptionType::Dh).await?;
    let collection = ss.get_default_collection().await?;

    collection
        .create_item(
            &format!("OTP - {account_id}"),
            HashMap::from([
                ("application", "my-otp-client"),
                ("account_id", account_id),
            ]),
            secret,
            true, // Replace existing matching secret
            "application/octet-stream",
        )
        .await?;

    Ok(())
}