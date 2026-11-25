use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{Orientation, prelude::*};

use crate::{manual, secret, token};

pub struct AccountList {
    pub widget: gtk::Box,
    search: gtk::SearchEntry,
    cards: gtk::Box,
    message: gtk::Label,
    rows: RefCell<Vec<(secret::AccountSummary, gtk::Box)>>,
    generation: Cell<u64>,
}

impl AccountList {
    pub fn new() -> Rc<Self> {
        let widget = gtk::Box::new(Orientation::Vertical, 12);
        widget.set_margin_top(12);
        widget.set_margin_bottom(12);
        widget.set_margin_start(12);
        widget.set_margin_end(12);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search accounts…"));
        search.set_tooltip_text(Some("Search by name or identity"));
        widget.append(&search);
        let cards = gtk::Box::new(Orientation::Vertical, 8);
        let message = gtk::Label::new(None);
        message.set_wrap(true);
        cards.append(&message);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .vexpand(true)
            .child(&cards)
            .build();
        widget.append(&scroll);
        let list = Rc::new(Self {
            widget,
            search,
            cards,
            message,
            rows: RefCell::new(Vec::new()),
            generation: Cell::new(0),
        });
        list.search.connect_changed(glib::clone!(
            #[weak]
            list,
            move |_| list.filter()
        ));
        list
    }

    fn filter(&self) {
        let rows = self.rows.borrow();
        if rows.is_empty() {
            return;
        }
        let query = self.search.text();
        let mut visible = 0;
        for (account, card) in rows.iter() {
            let matches = matches_query(account, &query);
            card.set_visible(matches);
            visible += usize::from(matches);
        }
        self.message.set_text("No accounts match your search.");
        self.message.set_visible(visible == 0);
    }

    fn clear(&self) {
        for (_, card) in self.rows.borrow_mut().drain(..) {
            self.cards.remove(&card);
        }
    }

    fn show_message(&self, message: &str) {
        self.message.set_text(message);
        self.message.set_visible(true);
    }
}

fn matches_query(account: &secret::AccountSummary, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    account.name.to_lowercase().contains(&query) || account.identity.to_lowercase().contains(&query)
}

pub fn refresh(window: &gtk::ApplicationWindow, content: &Rc<AccountList>) {
    content.clear();
    content.show_message("Loading accounts…");
    let generation = content.generation.get().wrapping_add(1);
    content.generation.set(generation);
    let window = window.clone();
    let content = content.clone();
    glib::spawn_future_local(async move {
        let accounts = secret::list_accounts().await;
        if content.generation.get() != generation {
            return;
        }
        match accounts {
            Ok(accounts) if accounts.is_empty() => {
                content.show_message("No saved accounts yet. Click + to add one.");
            }
            Ok(accounts) => {
                for account in accounts {
                    let card = account_card(&window, &content, &account);
                    content.cards.append(&card);
                    content.rows.borrow_mut().push((account, card));
                }
                content.filter();
            }
            Err(error) => {
                content.show_message(&format!("Could not load accounts: {error}"));
            }
        }
    });
}

fn account_card(
    window: &gtk::ApplicationWindow,
    content: &Rc<AccountList>,
    account: &secret::AccountSummary,
) -> gtk::Box {
    let card = gtk::Box::new(Orientation::Horizontal, 6);
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.set_tooltip_text(Some("Copy OTP token to clipboard"));
    card.append(&token::account_button(account, &copy));
    let actions = gtk::Box::new(Orientation::Vertical, 4);
    actions.set_valign(gtk::Align::Center);
    card.append(&actions);
    let menu = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(format!("More actions for {}", account.name))
        .build();
    let popover = gtk::Popover::new();
    let items = gtk::Box::new(Orientation::Vertical, 4);
    let edit = gtk::Button::with_label("Edit");
    edit.add_css_class("flat");
    items.append(&edit);
    let edit_account = account.clone();
    edit.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        popover,
        move |_| {
            popover.popdown();
            manual::show_edit(&window, &content, &edit_account);
        }
    ));
    let delete = gtk::Button::with_label("Delete");
    delete.add_css_class("flat");
    delete.add_css_class("destructive-action");
    items.append(&delete);
    let account = account.clone();
    delete.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        card,
        #[weak]
        popover,
        move |_| {
            popover.popdown();
            confirm_delete(&window, &content, &card, &account);
        }
    ));
    popover.set_child(Some(&items));
    menu.set_popover(Some(&popover));
    actions.append(&menu);
    actions.append(&copy);
    card
}

fn confirm_delete(
    window: &gtk::ApplicationWindow,
    content: &Rc<AccountList>,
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
    content: Rc<AccountList>,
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

    refresh(&window, &content);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_names_and_identities_without_case_or_outer_spaces() {
        let account = secret::AccountSummary {
            id: "private-id".into(),
            name: "GitHub".into(),
            identity: "Älice@example.com".into(),
            icon: crate::icons::DEFAULT.into(),
        };
        for query in ["", "  ", " GITHUB ", "hub", "äLICE", "EXAMPLE.COM"] {
            assert!(matches_query(&account, query));
        }
        for query in ["gitlab", "private-id"] {
            assert!(!matches_query(&account, query));
        }
    }
}
