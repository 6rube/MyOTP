pub const DEFAULT: &str = "dialog-password-symbolic";

pub const CHOICES: &[(&str, &str)] = &[
    ("Key", DEFAULT),
    ("Mail", "mail-unread-symbolic"),
    ("Work", "folder-symbolic"),
    ("Web", "web-browser-symbolic"),
    ("Computer", "computer-symbolic"),
    ("Phone", "phone-symbolic"),
    ("Games", "applications-games-symbolic"),
    ("Favorite", "starred-symbolic"),
    ("Cloud", "folder-remote-symbolic"),
    ("Security", "security-high-symbolic"),
];

pub fn normalize(icon: &str) -> &'static str {
    CHOICES
        .iter()
        .find(|(_, name)| *name == icon)
        .map(|(_, name)| *name)
        .unwrap_or(DEFAULT)
}
