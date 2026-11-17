use std::{io::Read, path::PathBuf};

use gtk::{gio, prelude::*};
use zeroize::Zeroizing;

use crate::{accounts, backup, secret, transfer::Format};

#[derive(Clone, Copy)]
enum Operation {
    Import,
    Export,
}

impl Operation {
    fn label(self) -> &'static str {
        match self {
            Self::Import => "Import",
            Self::Export => "Export",
        }
    }
}

pub fn build(
    window: &gtk::ApplicationWindow,
    content: &std::rc::Rc<accounts::AccountList>,
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Menu")
        .build();
    let popover = gtk::Popover::new();
    let items = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for operation in [Operation::Import, Operation::Export] {
        let button = gtk::Button::with_label(operation.label());
        button.add_css_class("flat");
        button.connect_clicked(glib::clone!(
            #[weak]
            window,
            #[weak]
            content,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                choose_format(&window, &content, operation);
            }
        ));
        items.append(&button);
    }
    let about = gtk::Button::with_label("About MyOTP");
    about.add_css_class("flat");
    about.connect_clicked(glib::clone!(
        #[weak] window,
        #[weak] popover,
        move |_| {
            popover.popdown();
            let dialog = gtk::AboutDialog::builder()
                .transient_for(&window).modal(true).destroy_with_parent(true)
                .logo_icon_name("io.github._6rube.MyOTP")
                .program_name("MyOTP").version(env!("CARGO_PKG_VERSION"))
                .comments("An OTP authenticator for Linux. Supports TOTP and HOTP, camera QR scanning, and FreeOTP, Aegis, Google migration, and otpauth file import/export. Secrets are stored in your system keyring.")
                .build();
            dialog.present();
        }
    ));
    items.append(&about);
    popover.set_child(Some(&items));
    menu.set_popover(Some(&popover));
    menu
}

fn choose_format(
    window: &gtk::ApplicationWindow,
    content: &std::rc::Rc<accounts::AccountList>,
    operation: Operation,
) {
    let dialog = gtk::Dialog::builder()
        .title(format!("{} format", operation.label()))
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(360)
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.add_button("Continue", gtk::ResponseType::Accept);
    let body = dialog.content_area();
    body.set_spacing(12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(16);
    body.set_margin_end(16);
    let formats = gtk::DropDown::from_strings(&Format::ALL.map(Format::label));
    body.append(&formats);
    let google_note = gtk::Label::new(Some(
        "Google migration uses text files with one otpauth-migration:// URI per line. QR images and camera scanning of migration codes are not supported here.",
    ));
    google_note.set_wrap(true);
    google_note.set_visible(false);
    body.append(&google_note);
    formats.connect_selected_notify(move |formats| {
        google_note
            .set_visible(Format::ALL.get(formats.selected() as usize) == Some(&Format::Google));
    });
    let note = gtk::Label::new(Some(
        "Aegis JSON, Google migration, and URI files contain unencrypted secrets. Anyone with the file can generate your codes.",
    ));
    note.set_wrap(true);
    body.append(&note);
    dialog.connect_response(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        move |dialog, response| {
            let format = Format::ALL.get(formats.selected() as usize).copied();
            dialog.close();
            if response == gtk::ResponseType::Accept
                && let Some(format) = format
            {
                choose_file(&window, &content, operation, format);
            }
        }
    ));
    dialog.present();
}

fn choose_file(
    window: &gtk::ApplicationWindow,
    content: &std::rc::Rc<accounts::AccountList>,
    operation: Operation,
    format: Format,
) {
    let action = match operation {
        Operation::Import => gtk::FileChooserAction::Open,
        Operation::Export => gtk::FileChooserAction::Save,
    };
    let chooser = gtk::FileChooserNative::new(
        Some(&format!("{} {}", operation.label(), format.label())),
        Some(window),
        action,
        Some(operation.label()),
        Some("Cancel"),
    );
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(format.label()));
    filter.add_pattern(&format!("*.{}", format.extension()));
    chooser.add_filter(&filter);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    chooser.add_filter(&all);
    if matches!(operation, Operation::Export) {
        chooser.set_current_name(&format!("myotp-backup.{}", format.extension()));
    }
    chooser.connect_response(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        move |chooser, response| {
            let file = chooser.file();
            chooser.destroy();
            if response != gtk::ResponseType::Accept {
                return;
            }
            match file.and_then(|file| file.path()) {
                Some(path) => transfer_dialog(&window, &content, operation, format, path),
                None => message(
                    &window,
                    "Select a local file",
                    "This operation requires a file on your device.",
                ),
            }
        }
    ));
    chooser.show();
}

fn transfer_dialog(
    window: &gtk::ApplicationWindow,
    content: &std::rc::Rc<accounts::AccountList>,
    operation: Operation,
    format: Format,
    path: PathBuf,
) {
    let dialog = gtk::Dialog::builder()
        .title(format!("{} backup", operation.label()))
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(360)
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.add_button(operation.label(), gtk::ResponseType::Accept);
    let body = dialog.content_area();
    body.set_spacing(12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(16);
    body.set_margin_end(16);
    let instruction = gtk::Label::new(Some(match (operation, format.encrypted()) {
        (Operation::Import, false) => {
            "Import accounts from this file. Existing accounts will be kept."
        }
        (Operation::Export, false) => {
            "This file will contain unencrypted secrets. Anyone with the file can generate your codes. Store it securely and delete transfer copies when finished."
        }
        (Operation::Import, true) => {
            "Enter the master password used to create this FreeOTP Android 2.x backup. FreeOTP 1.x backups are not supported. Existing accounts will be kept."
        }
        (Operation::Export, true) => {
            "Choose a password to encrypt your backup. You will need it to import the backup in MyOTP or FreeOTP Android 2.x. FreeOTP 1.x cannot restore this format."
        }
    }));
    instruction.set_wrap(true);
    body.append(&instruction);
    let password = gtk::PasswordEntry::builder().show_peek_icon(true).build();
    if format.encrypted() {
        body.append(&gtk::Label::new(Some("Password")));
        body.append(&password);
    }
    let confirmation = gtk::PasswordEntry::builder().show_peek_icon(true).build();
    if format.encrypted() && matches!(operation, Operation::Export) {
        body.append(&gtk::Label::new(Some("Confirm password")));
        body.append(&confirmation);
    }
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    body.append(&status);
    dialog.connect_response(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        move |dialog, response| {
            if response != gtk::ResponseType::Accept {
                dialog.close();
                return;
            }
            let entered = Zeroizing::new(password.text().to_string());
            if format.encrypted() && entered.is_empty() {
                status.set_text("Enter a password.");
                return;
            }
            if format.encrypted()
                && matches!(operation, Operation::Export)
                && entered.as_str() != confirmation.text().as_str()
            {
                status.set_text("The passwords do not match.");
                return;
            }
            dialog.set_response_sensitive(gtk::ResponseType::Accept, false);
            dialog.set_response_sensitive(gtk::ResponseType::Cancel, false);
            dialog.set_deletable(false);
            password.set_text("");
            confirmation.set_text("");
            status.set_text("Working…");
            let path = path.clone();
            let dialog = dialog.clone();
            let window = window.clone();
            let content = content.clone();
            let status = status.clone();
            glib::spawn_future_local(async move {
                let result = match operation {
                    Operation::Import => import_file(path, format, entered).await,
                    Operation::Export => export_file(path, format, entered).await,
                };
                if matches!(operation, Operation::Import) {
                    accounts::refresh(&window, &content);
                }
                match result {
                    Ok(summary) => {
                        dialog.close();
                        message(&window, "Backup complete", &summary);
                    }
                    Err(error) => {
                        status.set_text(&error);
                        dialog.set_deletable(true);
                        dialog.set_response_sensitive(gtk::ResponseType::Accept, true);
                        dialog.set_response_sensitive(gtk::ResponseType::Cancel, true);
                    }
                }
            });
        }
    ));
    dialog.present();
}

async fn export_file(
    path: PathBuf,
    format: Format,
    password: Zeroizing<String>,
) -> Result<String, String> {
    let accounts = secret::export_accounts()
        .await
        .map_err(|error| error.to_string())?;
    let count = accounts.len();
    let bytes = tokio::task::spawn_blocking(move || format.export(&accounts, &password))
        .await
        .map_err(|_| "Could not prepare the backup.".to_owned())?
        .map_err(|error| error.to_string())?;
    gio::File::for_path(path)
        .replace_contents_future(
            bytes,
            None,
            false,
            gio::FileCreateFlags::PRIVATE | gio::FileCreateFlags::REPLACE_DESTINATION,
        )
        .await
        .map_err(|(_, error)| format!("Could not save backup: {error}"))?;
    Ok(format!("Exported {count} accounts as {}.", format.label()))
}

async fn import_file(
    path: PathBuf,
    format: Format,
    password: Zeroizing<String>,
) -> Result<String, String> {
    let imported = tokio::task::spawn_blocking(move || -> backup::BackupResult<_> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take((backup::MAX_FILE_SIZE + 1) as u64)
            .read_to_end(&mut bytes)?;
        format.import(&bytes, &password)
    })
    .await
    .map_err(|_| "Could not read the backup.".to_owned())?
    .map_err(|error| error.to_string())?;
    let mut existing = secret::export_accounts()
        .await
        .map_err(|error| error.to_string())?;
    let mut added = 0;
    let mut skipped = 0;
    for account in imported {
        let key = crate::otp::decode_secret(&account.secret).map_err(str::to_owned)?;
        let duplicate = existing.iter().any(|saved| {
            saved.name == account.name
                && saved.identity == account.identity
                && saved.kind == account.kind
                && saved.algorithm == account.algorithm
                && saved.digits == account.digits
                && saved.period == account.period
                && crate::otp::decode_secret(&saved.secret).is_ok_and(|secret| secret == key)
        });
        if duplicate {
            skipped += 1;
            continue;
        }
        secret::write_account(&account).await.map_err(|error|
            format!("Import stopped after {added} accounts were saved: {error}. You can retry; matching accounts will be skipped."))?;
        existing.push(account);
        added += 1;
    }
    Ok(format!(
        "Imported {added} accounts. Skipped {skipped} matching accounts; their counters were kept."
    ))
}

fn message(window: &gtk::ApplicationWindow, title: &str, detail: &str) {
    let dialog = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .message_type(gtk::MessageType::Info)
        .buttons(gtk::ButtonsType::Close)
        .text(title)
        .secondary_text(detail)
        .build();
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.present();
}
