//! Exercise the foreground receiver without installing a process-wide test delegate.

use super::*;
use tokio::sync::Notify;

#[gpui_kit::test]
fn system_quit_waits_for_a_workspace_and_reentry_never_accepts_a_ticket(cx: &mut TestAppContext) {
    static REQUESTS: Notify = Notify::const_new();
    REQUESTS.notify_one();
    REQUESTS.notify_one();
    let owner = mount(cx, vec![]);
    cx.update_window(owner.window, |_, window, cx| {
        let draft = owner.workspace.read(cx).command.clone();
        draft.update(cx, |draft, cx| draft.set_value("unsent draft", window, cx));
    })
    .checked("seed a draft while the initial window is opening");

    let _listener = cx.update(|cx| {
        assert!(owner.workspace.read(cx).close_review.is_none());
        crate::native_quit::listen(&REQUESTS, cx)
    });
    let check_review = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update(|cx| {
            let view = owner.workspace.read(cx);
            assert_eq!(view.command.read(cx).value().as_str(), "unsent draft");
            assert!(!view.app_windows.read(cx).quitting);
            assert!(view.closing.is_none());
            view.close_review
                .as_ref()
                .ok_or("missing quit review")
                .checked("system quit must present a review")
                .id
        })
    };
    let first = check_review(cx);
    REQUESTS.notify_one();
    assert_eq!(check_review(cx), first);

    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            view.cancel_window_close(window, cx);
            assert!(view.close_review.is_none());
        });
    })
    .checked("cancel system quit");
    cx.run_until_parked();
    cx.update(|cx| assert!(owner.workspace.read(cx).close_review.is_none()));
    REQUESTS.notify_one();
    assert_ne!(check_review(cx), first);
}
