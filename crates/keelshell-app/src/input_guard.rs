//! Preserve single-line credentials, destinations, editing literals and numeric limits.

use gpui_kit::component::{WindowExt, input::Input, notification::Notification};
use zeroize::Zeroizing;

struct RejectedSingleLinePaste;

fn preserves_text(value: &str) -> bool {
    !value.contains(['\t', '\r', '\n'])
}

/// Native paths must round-trip through the single-line editor verbatim.
/// Never feed a lossy path or normalized alias back to filesystem operations.
pub(crate) fn path_text(path: &std::path::Path) -> Option<&str> {
    path.to_str().filter(|text| preserves_text(text))
}

/// Kit strips tabs and rewrites line breaks before the field's validator
/// sees them. Reject the whole paste when normalization could change
/// the reviewed value, including a repeat count or a replacement string.
/// IME and multiline editors keep their ordinary editing path.
pub(crate) fn exact(input: Input) -> Input {
    input.on_paste(|item, window, cx| {
        let Some(text) = item.text().map(Zeroizing::new) else {
            return false;
        };
        if preserves_text(&text) {
            return false;
        }
        let message = crate::i18n::t(
            cx,
            "粘贴内容含制表符或换行，已保留原值。请核对后粘贴单行文本。",
            "Paste rejected because it includes a tab or line break. The original value is unchanged.",
        );
        window.push_notification(
            Notification::warning(message).id::<RejectedSingleLinePaste>(),
            cx,
        );
        true
    })
}
