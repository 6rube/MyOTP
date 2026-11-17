use gtk::{Orientation, prelude::*};

use crate::{accounts, camera, manual};

pub fn show(window: &gtk::ApplicationWindow, accounts: &std::rc::Rc<accounts::AccountList>) {
    let dialog = gtk::Dialog::builder()
        .title("Add OTP")
        .transient_for(window)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(350)
        .default_height(560)
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.connect_response(|dialog, _| dialog.close());

    let pages = gtk::Stack::new();
    pages.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    pages.set_margin_top(16);
    pages.set_margin_bottom(16);
    pages.set_margin_start(16);
    pages.set_margin_end(16);
    pages.set_vhomogeneous(false);

    let chooser = gtk::Box::new(Orientation::Vertical, 10);
    chooser.append(&navigation_button(
        &pages,
        "manual",
        "list-add-symbolic",
        "Manual",
    ));
    chooser.append(&navigation_button(
        &pages,
        "camera",
        "camera-photo-symbolic",
        "QR-Code",
    ));
    pages.add_named(&chooser, Some("choose"));

    let manual_page = manual::build_page(
        &dialog,
        glib::clone!(
            #[weak]
            window,
            #[weak]
            accounts,
            move || accounts::refresh(&window, &accounts)
        ),
    );
    let camera_page = camera::build_page(
        &dialog,
        glib::clone!(
            #[weak]
            window,
            #[weak]
            accounts,
            move || accounts::refresh(&window, &accounts)
        ),
    );
    add_page(&pages, "manual", &manual_page);
    add_page(&pages, "camera", &camera_page);

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&pages)
        .build();
    dialog.content_area().append(&scroll);
    dialog.present();
}

fn add_page(pages: &gtk::Stack, name: &str, page: &gtk::Box) {
    let back = gtk::Button::with_label("Back");
    back.connect_clicked(glib::clone!(
        #[weak]
        pages,
        move |_| pages.set_visible_child_name("choose")
    ));
    page.prepend(&back);
    pages.add_named(page, Some(name));
}

fn navigation_button(
    pages: &gtk::Stack,
    page_name: &'static str,
    icon_name: &str,
    label: &str,
) -> gtk::Button {
    let content = gtk::Box::new(Orientation::Horizontal, 6);
    content.append(&gtk::Image::from_icon_name(icon_name));
    content.append(&gtk::Label::new(Some(label)));
    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.connect_clicked(glib::clone!(
        #[weak]
        pages,
        move |_| pages.set_visible_child_name(page_name)
    ));
    button
}
