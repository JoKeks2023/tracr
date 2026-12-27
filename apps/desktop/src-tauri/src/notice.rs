//! Notices (T-0061). In the bundled Mac app they go through macOS' own
//! `UserNotifications`: a click is reported at any time, without a thread per
//! notice, and a session has one notice that is replaced, not a pile.
//! Elsewhere, and in an unbundled debug run, the Tauri plugin shows them.

use tauri::Manager;
use tauri_plugin_notification::NotificationExt;
use tracr_app::{Reader, notices};

/// Asks once whether tracr may notify, and starts to listen for clicks.
pub fn init(app: &tauri::AppHandle, ask: bool) {
    #[cfg(target_os = "macos")]
    if mac::bundled() {
        return mac::init(app, ask);
    }
    if ask {
        let _ = app.notification().request_permission();
    }
}

/// Shows a notice. With a session (Claude's own id) it replaces that session's
/// earlier one, and a click leads to the session. In the quiet hours nothing is
/// shown, nor for a session of a muted project; nothing is made up for later.
pub fn show(app: &tauri::AppHandle, title: &str, body: &str, session: Option<&str>) {
    notify(app, title, body, session, None);
}

fn notify(
    app: &tauri::AppHandle,
    title: &str,
    body: &str,
    session: Option<&str>,
    kept: Option<u64>,
) {
    let dir = app.state::<crate::Ctx>().dir();
    let prefs = dir.as_deref().map(notices::load).unwrap_or_default();
    let muted = || {
        let (Some(s), Ok(d)) = (session, &dir) else {
            return false;
        };
        Reader::open(d)
            .and_then(|r| r.muted(s, &prefs))
            .unwrap_or(false)
    };
    if prefs.quiet_now() || muted() {
        return;
    }
    #[cfg(target_os = "macos")]
    if mac::bundled() {
        return mac::show(title, body, session, kept, prefs.sound);
    }
    let _ = (session, kept);
    let _ = app.notification().builder().title(title).body(body).show();
}

/// As [`show`], but it stays when the session goes on.
pub fn show_kept(app: &tauri::AppHandle, title: &str, body: &str, session: Option<&str>) {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    notify(app, title, body, session, Some(n));
}

/// Takes back the notice of a session that no longer waits.
pub fn withdraw(session: &str) {
    #[cfg(target_os = "macos")]
    if mac::bundled() {
        mac::withdraw(session);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = session;
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::atomic::{AtomicU64, Ordering};

    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AnyThread, DefinedClass, define_class, msg_send};
    use objc2_foundation::{NSArray, NSBundle, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
        UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
        UNNotificationRequest, UNNotificationResponse, UNNotificationSound,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };

    const SESSION: &str = "session:";

    /// The notification centre of macOS ends a process that is not in a bundle.
    pub fn bundled() -> bool {
        let b = NSBundle::mainBundle();
        b.bundleIdentifier().is_some() && b.bundlePath().to_string().ends_with(".app")
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and the class has no `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "TracrNoticeDelegate"]
        #[ivars = tauri::AppHandle]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            /// Shown even while a tracr window is in front.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notice: &UNNotification,
                done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                done.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &DynBlock<dyn Fn()>,
            ) {
                // SAFETY: a constant of the framework.
                let clicked = &*response.actionIdentifier()
                    == unsafe { UNNotificationDefaultActionIdentifier };
                if clicked {
                    let id = response.notification().request().identifier().to_string();
                    let session = id.strip_prefix(SESSION).and_then(|s| s.split('#').next());
                    crate::notice_clicked(self.ivars(), session);
                }
                done.call(());
            }
        }
    );

    pub fn init(app: &tauri::AppHandle, ask: bool) {
        let this = Delegate::alloc().set_ivars(app.clone());
        // SAFETY: `init` of NSObject.
        let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The centre keeps a weak reference only; the delegate lives as long as the app.
        std::mem::forget(delegate);
        if ask {
            center.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &RcBlock::new(|_, _| {}),
            );
        }
    }

    pub fn show(title: &str, body: &str, session: Option<&str>, kept: Option<u64>, sound: bool) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let id = match session {
            Some(s) => match kept {
                // An identifier of its own: nothing replaces it or takes it back.
                Some(n) => format!("{SESSION}{s}#{}-{n}", crate::now_ms()),
                None => format!("{SESSION}{s}"),
            },
            None => format!(
                "tracr:{}:{}",
                crate::now_ms(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ),
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        if sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&id),
            &content,
            None,
        );
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    }

    pub fn withdraw(session: &str) {
        let id = NSString::from_str(&format!("{SESSION}{session}"));
        UNUserNotificationCenter::currentNotificationCenter()
            .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&[id]));
    }
}
