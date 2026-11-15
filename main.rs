
use std::println;

use gtk::prelude::*;

mod secret;
mod manual;


fn on_activate(application: &gtk::Application) {
    let window = gtk::ApplicationWindow::new(application);
    window.set_default_size(360, 640);
    let header = gtk::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Box::new(
    gtk::Orientation::Horizontal,
    0,
    )));

    let tiltle = gtk::Label::new(Some("MyOTP"));
    header.pack_start(&tiltle);

    let add_button = gtk::Button::from_icon_name("list-add-symbolic");
    add_button.set_tooltip_text(Some("Add new Token"));
    add_button.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| {
            open_add_token_dialog(&window);
        }
    ));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let secrets = get_all_secrets();

    for _secret in &secrets {
        let secret_label = gtk::Label::new(Some("aaa"));
        content.append(&secret_label);
    }

window.set_child(Some(&content));
    header.pack_end(&add_button);
    window.set_titlebar(Some(&header));
    window.present();
}

fn open_add_token_dialog(window: &gtk::ApplicationWindow){
    let dialog = gtk::Dialog::builder()
        .title("Add OTP")
        .transient_for(window)
        .modal(true)
        .default_width(350)
        .build();
     dialog.present();
}

fn get_all_secrets() -> Vec<String> {
    let mut secrets = Vec::new();
    if let Ok(entries) = std::fs::read_dir("secrets") {
        for entry in entries {
            if let Ok(entry) = entry {
                if let Some(file_name) = entry.file_name().to_str() {
                    secrets.push(file_name.to_string());
                }
            }
        }
    }
    secrets
}

fn main() {
    let app = gtk::Application::builder()
        .application_id("com.github.gtk-rs.examples.basic")
        .build();
    app.connect_activate(on_activate);
    app.run();
}