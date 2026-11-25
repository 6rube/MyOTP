use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=data/myotp.gresource.xml");
    println!("cargo:rerun-if-changed=data/logo.png");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo must set OUT_DIR"))
        .join("myotp.gresource");
    let status = Command::new("glib-compile-resources")
        .arg("data/myotp.gresource.xml")
        .arg("--sourcedir=data")
        .arg("--target")
        .arg(output)
        .status()
        .expect("Install glib-compile-resources (libglib2.0-dev-bin on Debian) to build MyOTP");
    assert!(
        status.success(),
        "Could not compile the MyOTP icon resource"
    );
}
