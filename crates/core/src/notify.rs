#[cfg(target_os = "macos")]
use std::sync::OnceLock;

pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DesktopNotifier;

impl Notifier for DesktopNotifier {
    fn notify(&self, title: &str, body: &str) {
        rustyclam_protocol::notifications::prepare();
        #[cfg(target_os = "macos")]
        {
            static APPLICATION: OnceLock<()> = OnceLock::new();
            APPLICATION.get_or_init(|| {
                let _ = notify_rust::set_application(rustyclam_protocol::notifications::APP_ID);
            });
        }
        let mut notification = notify_rust::Notification::new();
        notification
            .appname("RustyClam")
            .summary(title)
            .body(body)
            .timeout(notify_rust::Timeout::Milliseconds(6000));
        #[cfg(target_os = "windows")]
        notification.app_id(rustyclam_protocol::notifications::APP_ID);
        let _ = notification.show();
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopNotifier;

impl Notifier for NoopNotifier {
    fn notify(&self, _title: &str, _body: &str) {}
}
