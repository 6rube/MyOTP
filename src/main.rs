
use glib::OptionArg::String;
use gtk::prelude::*;
mod camera;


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

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);

    let button_manual = create_icon_and_text_button("list-add-symbolic", "Manual");
    let button_qr = create_icon_and_text_button("camera-photo-symbolic", "QR-Code");

    button_qr.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| {
            open_add_token_dialog(&window);
        }
    ));

    content.append(&button_manual);
    content.append(&button_qr);

    dialog.set_child(Some(&content));

     dialog.present();
}

fn create_icon_and_text_button(icon_name: &str, text: &str) -> gtk::Button {
    let button = gtk::Button::new();
    let content = gtk::Box::new(
        gtk::Orientation::Horizontal,
        6
    );
    let icon = gtk::Image::from_icon_name(icon_name);
    let label = gtk::Label::new(Some(text));
    content.append(&icon);
    content.append(&label);
    button.set_child(Some(&content));
    return button
}

fn main() {
    let app = gtk::Application::builder()
        .application_id("com.github.gtk-rs.examples.basic")
        .build();
    app.connect_activate(on_activate);
    app.run();
}