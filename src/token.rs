use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gtk::prelude::*;

use crate::secret::{AccountSummary, RevealedToken};

#[derive(Clone)]
struct InlineView {
    button: glib::WeakRef<gtk::Button>,
    copy: glib::WeakRef<gtk::Button>,
    stack: glib::WeakRef<gtk::Stack>,
    code: glib::WeakRef<gtk::Label>,
    status: glib::WeakRef<gtk::Label>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
    generation: Rc<Cell<u64>>,
    lifetime: Rc<RefCell<Option<TokenLifetime>>>,
}

impl InlineView {
    fn restore_details(&self) {
        // Invalidate an outstanding keyring request when the row is hidden or removed.
        self.generation.set(self.generation.get().wrapping_add(1));
        self.lifetime.borrow_mut().take();
        if let Some(stack) = self.stack.upgrade() {
            stack.set_visible_child_name("details");
        }
        if let Some(code) = self.code.upgrade() {
            code.set_text("");
        }
        if let Some(status) = self.status.upgrade() {
            status.set_text("");
        }
        if let Some(button) = self.button.upgrade() {
            button.set_sensitive(true);
            button.set_tooltip_text(Some("Show OTP token"));
        }
        if let Some(copy) = self.copy.upgrade() {
            copy.set_sensitive(true);
            copy.set_tooltip_text(Some("Copy OTP token to clipboard"));
        }
    }

    fn copy_token(&self) -> bool {
        if self
            .lifetime
            .borrow()
            .as_ref()
            .and_then(TokenLifetime::remaining)
            .is_none()
        {
            return false;
        }
        let (Some(copy), Some(code)) = (self.copy.upgrade(), self.code.upgrade()) else {
            return false;
        };
        copy.clipboard().set_text(&code.text());
        copy.set_tooltip_text(Some("OTP token copied to clipboard"));
        true
    }

    fn hide(&self) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.remove();
        }
        self.restore_details();
    }
}

pub fn account_button(account: &AccountSummary, copy: &gtk::Button) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_hexpand(true);
    button.set_tooltip_text(Some("Show OTP token"));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_top(10);
    row.set_margin_bottom(10);
    row.set_margin_start(6);
    row.set_margin_end(6);
    let icon = gtk::Image::from_icon_name(&account.icon);
    icon.set_pixel_size(32);
    let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let name = gtk::Label::new(Some(&account.name));
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.add_css_class("heading");
    let identity = gtk::Label::new(Some(if account.identity.is_empty() {
        "No identity specified"
    } else {
        &account.identity
    }));
    identity.set_xalign(0.0);
    identity.set_ellipsize(gtk::pango::EllipsizeMode::End);
    identity.add_css_class("dim-label");
    details.append(&name);
    details.append(&identity);

    let revealed = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let code = gtk::Label::new(None);
    code.set_xalign(0.0);
    let attributes = gtk::pango::AttrList::new();
    attributes.insert(gtk::pango::AttrSize::new(22 * gtk::pango::SCALE));
    attributes.insert(gtk::pango::AttrString::new_family("monospace"));
    code.set_attributes(Some(&attributes));
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    status.add_css_class("dim-label");
    revealed.append(&code);
    revealed.append(&status);
    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.add_named(&details, Some("details"));
    stack.add_named(&revealed, Some("token"));
    row.append(&icon);
    row.append(&stack);
    button.set_child(Some(&row));
    let view = InlineView {
        button: button.downgrade(),
        copy: copy.downgrade(),
        stack: stack.downgrade(),
        code: code.downgrade(),
        status: status.downgrade(),
        timer: Rc::new(RefCell::new(None)),
        generation: Rc::new(Cell::new(0)),
        lifetime: Rc::new(RefCell::new(None)),
    };
    let unmap_view = view.clone();
    button.connect_unmap(move |_| unmap_view.hide());
    let copy_view = view.clone();
    let copy_id = account.id.clone();
    copy.connect_clicked(move |_| {
        if !copy_view.copy_token() {
            copy_view.hide();
            load_token(copy_id.clone(), copy_view.clone(), true);
        }
    });
    let id = account.id.clone();
    button.connect_clicked(move |_| {
        let Some(stack) = view.stack.upgrade() else {
            return;
        };
        if stack.visible_child_name().as_deref() == Some("token") {
            view.hide();
        } else {
            load_token(id.clone(), view.clone(), false);
        }
    });
    button
}

fn remaining_in_step(period: u64, shown_step: u64, now: u64) -> Option<u64> {
    if period == 0 || now / period != shown_step {
        return None;
    }
    Some(period - now % period)
}

fn unix_seconds() -> Result<u64, &'static str> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|now| now.as_secs())
        .map_err(|_| "Your system clock is before the Unix epoch.")
}

#[derive(Clone)]
enum TokenLifetime {
    Totp { period: u64, step: u64 },
    Hotp { until: Instant },
}

impl TokenLifetime {
    fn remaining(&self) -> Option<u64> {
        match self {
            Self::Totp { period, step } => remaining_in_step(*period, *step, unix_seconds().ok()?),
            Self::Hotp { until } => {
                let remaining = until.checked_duration_since(Instant::now())?;
                Some(remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0))
            }
        }
    }

    fn caption(&self, seconds: u64) -> String {
        match self {
            Self::Totp { .. } => format!("Expires in {seconds}s · Click to hide"),
            Self::Hotp { .. } => format!("Hides in {seconds}s · Click to hide"),
        }
    }
}

fn load_token(id: String, view: InlineView, copy_to_clipboard: bool) {
    let (Some(button), Some(copy), Some(stack), Some(code), Some(status)) = (
        view.button.upgrade(),
        view.copy.upgrade(),
        view.stack.upgrade(),
        view.code.upgrade(),
        view.status.upgrade(),
    ) else {
        return;
    };
    button.set_sensitive(false);
    copy.set_sensitive(false);
    stack.set_visible_child_name("token");
    code.set_text("Loading…");
    status.set_text("");
    let generation = view.generation.get();
    glib::spawn_future_local(async move {
        let result = crate::secret::reveal_token(&id).await;
        if generation != view.generation.get() || !button.is_mapped() {
            return;
        }
        button.set_sensitive(true);
        copy.set_sensitive(true);
        button.set_tooltip_text(Some("Hide OTP token"));
        let (token, lifetime) = match result.and_then(prepare_display) {
            Ok(display) => display,
            Err(error) => {
                code.set_text("Unavailable");
                status.set_text("Click to return and try again");
                button.set_tooltip_text(Some(&format!("Could not generate token: {error}")));
                return;
            }
        };
        code.set_text(&token);
        *view.lifetime.borrow_mut() = Some(lifetime.clone());
        if copy_to_clipboard {
            view.copy_token();
        }
        start_expiry_timer(&view, lifetime);
    });
}

fn prepare_display(
    token: RevealedToken,
) -> Result<(String, TokenLifetime), Box<dyn std::error::Error>> {
    match token {
        RevealedToken::Totp(account) => {
            let now = unix_seconds()?;
            let (code, _) = account.totp(now)?;
            let lifetime = TokenLifetime::Totp {
                period: account.period,
                step: now / account.period,
            };
            Ok((code, lifetime))
        }
        RevealedToken::Hotp { code } => {
            let lifetime = TokenLifetime::Hotp {
                until: Instant::now() + Duration::from_secs(30),
            };
            Ok((code, lifetime))
        }
    }
}

fn start_expiry_timer(view: &InlineView, lifetime: TokenLifetime) {
    let Some(seconds) = lifetime.remaining() else {
        view.hide();
        return;
    };
    if let Some(status) = view.status.upgrade() {
        status.set_text(&lifetime.caption(seconds));
    }

    let timer_view = view.clone();
    let timer = glib::timeout_add_local(Duration::from_millis(100), move || {
        let visible = timer_view
            .button
            .upgrade()
            .is_some_and(|button| button.is_mapped());
        if let (Some(seconds), true) = (lifetime.remaining(), visible) {
            if let Some(status) = timer_view.status.upgrade() {
                status.set_text(&lifetime.caption(seconds));
            }
            return glib::ControlFlow::Continue;
        }

        // Break removes this source; dropping its ID prevents a second removal.
        timer_view.timer.borrow_mut().take();
        timer_view.restore_details();
        glib::ControlFlow::Break
    });
    *view.timer.borrow_mut() = Some(timer);
}

#[cfg(test)]
mod tests {
    use super::remaining_in_step;

    #[test]
    fn hide_at_refresh_boundary_not_after_a_full_interval() {
        assert_eq!(remaining_in_step(30, 1, 58), Some(2));
        assert_eq!(remaining_in_step(30, 1, 59), Some(1));
        assert_eq!(remaining_in_step(30, 1, 60), None);
    }

    #[test]
    fn custom_intervals_and_clock_changes_hide_old_codes() {
        assert_eq!(remaining_in_step(60, 2, 120), Some(60));
        assert_eq!(remaining_in_step(60, 2, 179), Some(1));
        assert_eq!(remaining_in_step(60, 2, 180), None);
        assert_eq!(remaining_in_step(60, 2, 119), None);
        assert_eq!(remaining_in_step(60, 2, 300), None);
        assert_eq!(remaining_in_step(0, 0, 0), None);
    }
}
