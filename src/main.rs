use gtk::prelude::*;

mod accounts;
mod add_account;
mod backup;
mod camera;
mod icons;
mod manual;
mod menu;
mod otp;
mod qr;
mod secret;
mod token;
mod transfer;

fn on_activate(application: &gtk::Application) {
    let window = gtk::ApplicationWindow::new(application);
    window.set_default_size(360, 640);
    window.set_title(Some("MyOTP"));
    let header = gtk::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(Some("MyOTP"))));

    let content = accounts::AccountList::new();
    window.set_child(Some(&content.widget));
    accounts::refresh(&window, &content);

    let add_button = gtk::Button::from_icon_name("list-add-symbolic");
    add_button.set_tooltip_text(Some("Add new token"));
    add_button.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[strong]
        content,
        move |_| add_account::show(&window, &content)
    ));
    header.pack_end(&menu::build(&window, &content));
    header.pack_end(&add_button);
    window.set_titlebar(Some(&header));
    window.present();
}

fn main() {
    // Keep Tokio available while GTK runs its own main loop.
    let runtime = tokio::runtime::Runtime::new().expect("Failed to start Tokio runtime");
    let _runtime_guard = runtime.enter();
    gtk::gio::resources_register_include!("myotp.gresource")
        .expect("Could not register the MyOTP icon");
    let app = gtk::Application::builder()
        .application_id("io.github._6rube.MyOTP")
        .build();
    app.connect_startup(|_| {
        gtk::Window::set_default_icon_name("io.github._6rube.MyOTP");
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display)
                .add_resource_path("/io/github/_6rube/MyOTP/icons");
        }
    });
    app.connect_activate(on_activate);
    app.run();
}
