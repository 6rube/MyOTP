use gtk::prelude::*;
mod secret;

pub fn enter_secret_page(dialog: &gtk::Dialog) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let secret = gtk::Entry::new();
    let secret_name = gtk::Entry::new();
    
    secret.set_placeholder_text(Some("Your Secret"));
    secret_name.set_placeholder_text(Some("Secret Name"));

    let confirm_button = gtk::Button::from_icon_name("list-add-symbolic");

    confirm_button.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            secret::write_secret("my_account_id", secret.text().as_bytes()).unwrap();
            dialog.close();
        }
    ));

    content.append(&secret_name);
    content.append(&secret);
    content.append(&confirm_button);
    content
}