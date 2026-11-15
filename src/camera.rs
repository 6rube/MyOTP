use gtk::prelude::*;

pub fn scan_qr_code() -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let secret = gtk::Entry::new();
    secret.set_placeholder_text(Some("Your Secret"));
    let confirm_button = gtk::Button::from_icon_name("list-add-symbolic");

    content.append(&secret);
    content.append(&confirm_button);
    content
}