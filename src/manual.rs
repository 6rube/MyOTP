use std::rc::Rc;

use gtk::prelude::*;

use crate::otp::{Account, Algorithm, OtpKind};

struct ManualForm {
    fields: gtk::Box,
    name: gtk::Entry,
    identity: gtk::Entry,
    icon: gtk::DropDown,
    secret: gtk::PasswordEntry,
    kind: gtk::DropDown,
    digits: gtk::DropDown,
    algorithm: gtk::DropDown,
    period: gtk::Entry,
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
        let icon = gtk::DropDown::from_strings(
            &crate::icons::CHOICES
                .iter()
                .map(|(label, _)| *label)
                .collect::<Vec<_>>(),
        );
        icon.set_hexpand(true);
        let preview = gtk::Image::from_icon_name(crate::icons::DEFAULT);
        preview.set_pixel_size(32);
        let icon_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        icon_row.append(&preview);
        icon_row.append(&icon);
        icon.connect_selected_notify(move |icon| {
            if let Some((_, name)) = crate::icons::CHOICES.get(icon.selected() as usize) {
                preview.set_icon_name(Some(name));
            }
        });
        let kind = gtk::DropDown::from_strings(&["TOTP — time based", "HOTP — counter based"]);
        kind.set_selected(0);
        let digits = gtk::DropDown::from_strings(&["6 digits", "8 digits"]);
        let algorithm = gtk::DropDown::from_strings(&["SHA-1", "SHA-256", "SHA-512"]);
        let period = gtk::Entry::builder()
            .text("30")
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let counter = gtk::Entry::builder()
            .text("0")
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let period_row = field("Interval (seconds)", &period);
        let counter_row = field("Next counter", &counter);
        counter_row.set_visible(false);

        fields.append(&field("Secret name", &name));
        fields.append(&field("Identity (optional)", &identity));
        fields.append(&field("Icon", &icon_row));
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
            icon,
            secret,
            kind,
            digits,
            algorithm,
            period,
            counter,
        }
    }

    fn populate(&self, account: &Account, icon: &str) {
        self.name.set_text(&account.name);
        self.identity.set_text(&account.identity);
        self.icon.set_selected(
            crate::icons::CHOICES
                .iter()
                .position(|(_, name)| *name == icon)
                .unwrap_or(0) as u32,
        );
        self.secret
            .set_placeholder_text(Some("Leave blank to keep current secret"));
        self.kind
            .set_selected(u32::from(account.kind == OtpKind::Hotp));
        self.digits.set_selected(u32::from(account.digits == 8));
        self.algorithm.set_selected(match account.algorithm {
            Algorithm::Sha1 => 0,
            Algorithm::Sha256 => 1,
            Algorithm::Sha512 => 2,
        });
        self.period.set_text(&account.period.to_string());
        self.counter.set_text(&account.counter.to_string());
    }

    fn selected_icon(&self) -> &'static str {
        crate::icons::CHOICES
            .get(self.icon.selected() as usize)
            .map(|(_, name)| *name)
            .unwrap_or(crate::icons::DEFAULT)
    }

    fn read_account(&self, original: Option<&Account>) -> Result<Account, &'static str> {
        let kind = if self.kind.selected() == 0 {
            OtpKind::Totp
        } else {
            OtpKind::Hotp
        };
        let counter = if kind == OtpKind::Hotp {
            match self.counter.text().trim().parse::<u64>() {
                Ok(value)
                    if value < u64::MAX
                        || original.is_some_and(|account| account.counter == value) =>
                {
                    value
                }
                _ => {
                    self.counter.grab_focus();
                    return Err("Enter a whole counter from 0 to 18446744073709551614.");
                }
            }
        } else {
            original.map_or(0, |account| account.counter)
        };

        let period = if kind == OtpKind::Totp {
            match self.period.text().trim().parse::<u64>() {
                Ok(value) if value > 0 => value,
                _ => {
                    self.period.grab_focus();
                    return Err("Enter a positive whole interval in seconds.");
                }
            }
        } else {
            original.map_or(30, |account| account.period)
        };
        let account = Account {
            name: self.name.text().trim().to_owned(),
            identity: self.identity.text().trim().to_owned(),
            secret: if self.secret.text().is_empty() {
                original
                    .map(|account| account.secret.clone())
                    .unwrap_or_default()
            } else {
                self.secret.text().to_string()
            },
            kind,
            digits: if self.digits.selected() == 0 { 6 } else { 8 },
            algorithm: match self.algorithm.selected() {
                1 => Algorithm::Sha256,
                2 => Algorithm::Sha512,
                _ => Algorithm::Sha1,
            },
            period,
            counter,
        };
        account.validate()?;
        Ok(account)
    }
}

pub fn build_page(dialog: &gtk::Dialog, on_saved: impl Fn() + 'static) -> gtk::Box {
    build_form(dialog, None, on_saved)
}

fn build_form(
    dialog: &gtk::Dialog,
    existing: Option<(String, Account, String)>,
    on_saved: impl Fn() + 'static,
) -> gtk::Box {
    let form = ManualForm::new();
    if let Some((_, account, icon)) = &existing {
        form.populate(account, icon);
    }
    let save_label = if existing.is_some() {
        "Save changes"
    } else {
        "Add account"
    };
    let existing = Rc::new(existing);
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

    let save = gtk::Button::with_label(save_label);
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
            let account = match form
                .read_account(existing.as_ref().as_ref().map(|(_, account, _)| account))
            {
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
            dialog.set_response_sensitive(gtk::ResponseType::Cancel, false);
            dialog.set_deletable(false);

            let icon = form.selected_icon();
            let existing = existing.clone();
            let secret = form.secret.clone();
            let fields = form.fields.clone();
            let button = button.clone();
            let error_label = error_label.clone();
            let dialog = dialog.clone();
            let on_saved = on_saved.clone();
            glib::spawn_future_local(async move {
                let result = match existing.as_ref() {
                    Some((id, original, _)) => {
                        crate::secret::update_account(id, original, &account, icon).await
                    }
                    None => crate::secret::write_account_with_icon(&account, icon).await,
                };
                dialog.set_deletable(true);
                dialog.set_response_sensitive(gtk::ResponseType::Cancel, true);
                match result {
                    Ok(()) => {
                        secret.set_text("");
                        on_saved();
                        dialog.close();
                    }
                    Err(error) => {
                        fields.set_sensitive(true);
                        button.set_sensitive(true);
                        button.set_label(save_label);
                        error_label.set_text(&format!("Could not save account: {error}"));
                        error_label.set_visible(true);
                    }
                }
            });
        }
    ));
    content
}

pub fn show_edit(
    window: &gtk::ApplicationWindow,
    accounts: &Rc<crate::accounts::AccountList>,
    summary: &crate::secret::AccountSummary,
) {
    let dialog = gtk::Dialog::builder()
        .title("Edit account")
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(350)
        .default_height(560)
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.connect_response(|dialog, _| dialog.close());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(16);
    body.set_margin_end(16);
    let status = gtk::Label::new(Some("Loading account…"));
    status.set_wrap(true);
    body.append(&status);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&body)
        .build();
    dialog.content_area().append(&scroll);
    dialog.present();
    let summary = summary.clone();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        window,
        #[weak]
        accounts,
        async move {
            match crate::secret::read_account(&summary.id).await {
                Ok(account) if dialog.is_visible() => {
                    body.remove(&status);
                    let page = build_form(
                        &dialog,
                        Some((summary.id, account, summary.icon)),
                        glib::clone!(
                            #[weak]
                            window,
                            #[weak]
                            accounts,
                            move || crate::accounts::refresh(&window, &accounts)
                        ),
                    );
                    body.append(&page);
                }
                Ok(_) => {}
                Err(error) => status.set_text(&format!("Could not load account: {error}")),
            }
        }
    ));
}

fn field(label: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let title = gtk::Label::new(Some(label));
    title.set_xalign(0.0);
    row.append(&title);
    row.append(widget);
    row
}
