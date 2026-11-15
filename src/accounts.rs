use gtk::{Orientation, prelude::*};

use crate::{secret, token};

pub fn refresh(window: &gtk::ApplicationWindow, content: &gtk::Box) {
    clear(content);
    content.append(&gtk::Label::new(Some("Loading accounts…")));
    let window = window.clone();
    let content = content.clone();
    glib::spawn_future_local(async move {
        let accounts = secret::list_accounts().await;
        clear(&content);
        match accounts {
            Ok(accounts) if accounts.is_empty() => {
                show_message(&content, "No saved accounts yet. Click + to add one.");
            }
            Ok(accounts) => {
                for account in accounts {
                    content.append(&account_card(&window, &content, account));
                }
            }
            Err(error) => {
                show_message(&content, &format!("Could not load accounts: {error}"));
            }
        }
    });
}

fn account_card(
    window: &gtk::ApplicationWindow,
    content: &gtk::Box,
    account: secret::AccountSummary,
) -> gtk::Box {
    let card = gtk::Box::new(Orientation::Horizontal, 6);
    card.append(&token::account_button(&account));
    let delete = gtk::Button::from_icon_name("user-trash-symbolic");
    delete.set_tooltip_text(Some(&format!("Delete {}", account.name)));
    delete.set_valign(gtk::Align::Center);
    card.append(&delete);
    delete.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        card,
        move |_| confirm_delete(&window, &content, &card, &account)
    ));
    card
}

fn confirm_delete(
    window: &gtk::ApplicationWindow,
    content: &gtk::Box,
    card: &gtk::Box,
    account: &secret::AccountSummary,
) {
    let account_label = if account.identity.is_empty() {
        account.name.clone()
    } else {
        format!("{} ({})", account.name, account.identity)
    };
    let dialog = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .message_type(gtk::MessageType::Question)
        .text("Delete this account?")
        .secondary_text(format!(
            "Are you sure you want to delete {account_label}? Its saved secret will be removed from the keyring."
        ))
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    let confirm = dialog.add_button("Delete", gtk::ResponseType::Accept);
    confirm.add_css_class("destructive-action");
    dialog.set_default_response(gtk::ResponseType::Cancel);
    let id = account.id.clone();
    dialog.connect_response(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        card,
        move |dialog, response| {
            dialog.close();
            if response != gtk::ResponseType::Accept {
                return;
            }
            card.set_sensitive(false);
            glib::spawn_future_local(delete_account(
                window.clone(),
                content.clone(),
                card.clone(),
                id.clone(),
            ));
        }
    ));
    dialog.present();
}

async fn delete_account(
    window: gtk::ApplicationWindow,
    content: gtk::Box,
    card: gtk::Box,
    id: String,
) {
    if let Err(error) = secret::delete_account(&id).await {
        card.set_sensitive(true);
        let dialog = gtk::MessageDialog::builder()
            .transient_for(&window)
            .modal(true)
            .destroy_with_parent(true)
            .message_type(gtk::MessageType::Error)
            .buttons(gtk::ButtonsType::Close)
            .text("Could not delete account")
            .secondary_text(error.to_string())
            .build();
        dialog.connect_response(|dialog, _| dialog.close());
        dialog.present();
        return;
    }

    if card.parent().as_ref() != Some(content.upcast_ref()) {
        refresh(&window, &content);
        return;
    }
    content.remove(&card);
    if content.first_child().is_none() {
        show_message(&content, "No saved accounts yet. Click + to add one.");
    }
}

fn show_message(content: &gtk::Box, message: &str) {
    let label = gtk::Label::new(Some(message));
    label.set_wrap(true);
    content.append(&label);
}

fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}
