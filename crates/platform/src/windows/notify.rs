//! Toasts, through WinRT: a silent, short one with a title and one line of text. And a
//! message box, for a run that ends without a window.

use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};
use windows::core::{HSTRING, Result, h};

use crate::windows::identity;

/// What Windows shows, its two lines filled in by `toast`.
const LAYOUT: &str = "<toast duration=\"short\"><visual><binding template=\"ToastGeneric\">\
     <text/><text/></binding></visual><audio silent=\"true\"/></toast>";

/// Shows a silent, short toast with a title and one line of text, in place of the one before:
/// a run of songs leaves one in the notification centre, not a list. Blocks for a few
/// milliseconds of WinRT calls, so call it off the UI thread. Errors are logged, not
/// returned: a missing toast is not worth interrupting playback for.
pub fn notify(title: &str, text: &str) {
    let show = || {
        let app = HSTRING::from(app_id(identity::registered()));
        ToastNotificationManager::CreateToastNotifierWithId(&app)?.Show(&toast(title, text)?)
    };
    if let Err(e) = show() {
        log::warn!("notify: {e}");
    }
}

/// The toast. Windows replaces a toast with the next one of the same app and tag.
fn toast(title: &str, text: &str) -> Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(LAYOUT))?;
    let lines = xml.GetElementsByTagName(h!("text"))?;
    for (line, said) in [title, text].into_iter().enumerate() {
        lines
            .Item(line as u32)?
            .SetInnerText(&HSTRING::from(said))?;
    }
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(h!("song"))?;
    Ok(toast)
}

/// Windows PowerShell's AppUserModelID, which every PC has registered.
const POWERSHELL: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// Says `text` in a message box and waits for its OK: for a run that ends without a window.
pub fn alert(title: &str, text: &str) {
    // SAFETY: no owner window, and two NUL-terminated strings that outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

/// The AppUserModelID a toast goes out under. Windows drops toasts from an AUMID it has no
/// registration for, so featherplay's own is used only once this run has registered it
/// (`identity::registered`), which gives the toast featherplay's name and icon. Until then
/// (dev runs, `FEATHERPLAY_HOME`, a failed registration, or a toast that beats the
/// registration thread at startup) it borrows PowerShell's.
fn app_id(registered: bool) -> &'static str {
    if registered {
        identity::AUMID
    } else {
        POWERSHELL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made, never shown: each toast has the same tag, and its text as written.
    #[test]
    fn every_toast_takes_the_place_of_the_one_before() {
        let first = toast("Simon & Garfunkel <live>", "Bookends").unwrap();
        let second = toast("Another song", "").unwrap();
        assert_eq!(first.Tag().unwrap(), second.Tag().unwrap());
        assert!(!first.Tag().unwrap().is_empty());
        let said = first.Content().unwrap().InnerText().unwrap();
        assert_eq!(said.to_string(), "Simon & Garfunkel <live>Bookends");
    }

    #[test]
    fn toasts_go_out_as_the_app_only_once_it_is_registered() {
        assert_eq!(app_id(true), identity::AUMID, "registered");
        assert_eq!(app_id(false), POWERSHELL, "unregistered");
        // Nothing in this test process registers, so its toasts keep the fallback.
        assert!(!identity::registered(), "a run starts unregistered");
    }
}
