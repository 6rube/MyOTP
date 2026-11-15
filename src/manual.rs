use std::rc::Rc;

use gtk::prelude::*;

use crate::otp::{Account, Algorithm, OtpKind};

struct ManualForm {
    fields: gtk::Box,
    name: gtk::Entry,
    identity: gtk::Entry,
    secret: gtk::PasswordEntry,
    kind: gtk::DropDown,
    digits: gtk::DropDown,
    algorithm: gtk::DropDown,
    period: gtk::SpinButton,
    counter: gtk::Entry,
}

impl ManualForm {
    fn new() -> Self {
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let name = gtk::Entry::builder()
            .placeholder_text("e.g. GitHub")
            .build();
        let identity = gtk::Entry::builder()
            .placeholder_text("Username or email address")
            .build();
        let secret = gtk::PasswordEntry::builder().show_peek_icon(true).build();
        let kind = gtk::DropDown::from_strings(&["TOTP — time based", "HOTP — counter based"]);
        kind.set_selected(0);
        let digits = gtk::DropDown::from_strings(&["6 digits", "8 digits"]);
        let algorithm = gtk::DropDown::from_strings(&["SHA-1", "SHA-256", "SHA-512"]);
        let period = gtk::SpinButton::with_range(1.0, 86400.0, 1.0);
        period.set_value(30.0);
        let counter = gtk::Entry::builder()
            .text("0")
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let period_row = field("Interval (seconds)", &period);
        let counter_row = field("Starting counter", &counter);
        counter_row.set_visible(false);

        fields.append(&field("Secret name", &name));
        fields.append(&field("Identity (optional)", &identity));
        fields.append(&field("Secret (Base32)", &secret));
        fields.append(&field("OTP type", &kind));
        fields.append(&field("Code length", &digits));
        fields.append(&field("Algorithm", &algorithm));
        fields.append(&period_row);
        fields.append(&counter_row);
        kind.connect_selected_notify(move |kind| {
            let is_totp = kind.selected() == 0;
            period_row.set_visible(is_totp);
            counter_row.set_visible(!is_totp);
        });

        Self {
            fields,
            name,
            identity,
            secret,
            kind,
            digits,
            algorithm,
            period,
            counter,
        }
    }

    fn read_account(&self) -> Result<Account, &'static str> {
        let kind = if self.kind.selected() == 0 {
            OtpKind::Totp
        } else {
            OtpKind::Hotp
        };
        let counter = if kind == OtpKind::Hotp {
            match self.counter.text().trim().parse::<u64>() {
                Ok(value) if value < u64::MAX => value,
                _ => {
                    self.counter.grab_focus();
                    return Err("Enter a whole counter from 0 to 18446744073709551614.");
                }
            }
        } else {
            0
        };

        self.period.update();
        let account = Account {
            name: self.name.text().trim().to_owned(),
            identity: self.identity.text().trim().to_owned(),
            secret: self.secret.text().to_string(),
            kind,
            digits: if self.digits.selected() == 0 { 6 } else { 8 },
            algorithm: match self.algorithm.selected() {
                1 => Algorithm::Sha256,
                2 => Algorithm::Sha512,
                _ => Algorithm::Sha1,
            },
            period: self.period.value_as_int() as u64,
            counter,
        };
        account.validate()?;
        Ok(account)
    }
}

pub fn build_page(dialog: &gtk::Dialog, on_saved: impl Fn() + 'static) -> gtk::Box {
    let form = ManualForm::new();
    let on_saved = Rc::new(on_saved);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let hint = gtk::Label::new(Some("Use the settings supplied by your service."));
    hint.set_wrap(true);
    hint.set_xalign(0.0);
    hint.add_css_class("dim-label");

    let error_label = gtk::Label::new(None);
    error_label.set_wrap(true);
    error_label.set_xalign(0.0);
    error_label.add_css_class("error");
    error_label.set_visible(false);

    let save = gtk::Button::with_label("Add account");
    save.add_css_class("suggested-action");
    content.append(&form.fields);
    content.append(&hint);
    content.append(&error_label);
    content.append(&save);

    save.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |button| {
            error_label.set_visible(false);
            let account = match form.read_account() {
                Ok(account) => account,
                Err(error) => {
                    error_label.set_text(error);
                    error_label.set_visible(true);
                    return;
                }
            };
            form.fields.set_sensitive(false);
            button.set_sensitive(false);
            button.set_label("Saving…");

            let fields = form.fields.clone();
            let button = button.clone();
            let error_label = error_label.clone();
            let dialog = dialog.clone();
            let on_saved = on_saved.clone();
            glib::spawn_future_local(async move {
                match crate::secret::write_account(&account).await {
                    Ok(()) => {
                        on_saved();
                        dialog.close();
                    }
                    Err(error) => {
                        fields.set_sensitive(true);
                        button.set_sensitive(true);
                        button.set_label("Add account");
                        error_label.set_text(&format!("Could not save account: {error}"));
                        error_label.set_visible(true);
                    }
                }
            });
        }
    ));
    content
}

fn field(label: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let title = gtk::Label::new(Some(label));
    title.set_xalign(0.0);
    row.append(&title);
    row.append(widget);
    row
}
