
use gtk::{Stack, prelude::*, StackTransitionType,Orientation,Box};
mod camera;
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
    let stack = Stack::new();
    stack.set_transition_type(
    StackTransitionType::SlideLeftRight
    );
    let otp_add_type_picker = Box::new(Orientation::Vertical, 10);
    let add_type_camera = Box::new(Orientation::Vertical, 10);
    let add_type_manual = Box::new(Orientation::Vertical, 10);

    let button_manual = create_icon_and_text_button("list-add-symbolic", "Manual");
    let button_qr = create_icon_and_text_button("camera-photo-symbolic", "QR-Code");

    otp_add_type_picker.append(&button_manual);
    otp_add_type_picker.append(&button_qr);

    let manual_page = manual::enter_secret_page(&dialog);
    add_type_manual.append(&manual_page);
    let camera_page = camera::scan_qr_code();
    add_type_camera.append(&camera_page);

    stack.add_named(&otp_add_type_picker, Some("Choose Add Type"));
    stack.add_named(&add_type_camera, Some("Camera"));
    stack.add_named(&add_type_manual, Some("Manual"));

    let stack_clone = stack.clone();

    button_manual.connect_clicked(move |_| {
        stack_clone.set_visible_child_name("Manual");
    });


    dialog.set_child(Some(&stack));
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

