//! Route AppKit's ordinary termination requests through the same review as Cmd-Q.

use gpui_kit::{App, Global, Task};
use keelshell_platform::{MacTerminationError, MacTerminationReview};
use tokio::sync::Notify;

static REQUESTED: Notify = Notify::const_new();

struct SystemQuit {
    review: MacTerminationReview,
    _requests: Task<()>,
}

impl Global for SystemQuit {}

pub(crate) fn prepare() -> Result<MacTerminationReview, MacTerminationError> {
    // The delegate can be called while GPUI already holds its App borrow.
    // Notify coalesces bursts and queues one request even during setup.
    MacTerminationReview::install(|| REQUESTED.notify_one())
}

pub(crate) fn attach(review: MacTerminationReview, cx: &mut App) {
    // Start consuming only after the initial asynchronous open has registered
    // its workspace. An earlier quit stays pending until it has a review owner.
    let requests = listen(&REQUESTED, cx);
    cx.set_global(SystemQuit {
        review,
        _requests: requests,
    });
}

pub(crate) fn listen(requested: &'static Notify, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            requested.notified().await;
            cx.update(crate::app_windows::request_system_quit);
        }
    })
}

pub(crate) fn allow_final_exit(cx: &App) {
    if let Some(quit) = cx.try_global::<SystemQuit>() {
        quit.review.allow_next_termination();
    }
}
