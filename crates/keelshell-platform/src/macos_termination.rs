//! Veto ordinary AppKit termination until the desktop has finished its own review.
//! GPUI 0.3 registers its own delegate before launch. Its will-terminate callback
//! runs too late to cancel, so supply the missing optional method before run().

use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use objc2::{
    MainThreadMarker, ffi,
    runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply};

static WAKE: OnceLock<fn()> = OnceLock::new();
static PERMIT: AtomicBool = AtomicBool::new(false);

/// Failure to install or verify the native termination boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacTerminationError {
    /// AppKit setup must run on the main thread.
    WrongThread,
    /// The registered or active delegate differs from the supported GPUI delegate.
    UnexpectedDelegate,
    /// Another component already owns the decision, or this was installed twice.
    AlreadyHandled,
    /// The runtime did not provide or accept the expected AppKit method.
    InvalidMethod,
}

impl std::fmt::Display for MacTerminationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::WrongThread => "AppKit needs the main thread",
            Self::UnexpectedDelegate => "unexpected application delegate",
            Self::AlreadyHandled => "application termination already has a handler",
            Self::InvalidMethod => "application termination method is unavailable",
        })
    }
}

impl std::error::Error for MacTerminationError {}

/// Main-thread proof of a process-wide, one-time installation.
///
/// Apple's ordinary quit requests are synchronously cancelled. They wake the
/// application to run its existing review outside AppKit's delegate callback.
/// Forced process termination does not participate in this protocol.
pub struct MacTerminationReview(MainThreadMarker);

impl MacTerminationReview {
    /// Install before running GPUI. The wake function must only schedule work
    /// and must neither block nor re-enter the application.
    pub fn install(wake: fn()) -> Result<Self, MacTerminationError> {
        let main = MainThreadMarker::new().ok_or(MacTerminationError::WrongThread)?;
        let class = AnyClass::get(c"GPUIApplicationDelegate")
            .filter(|class| {
                class
                    .superclass()
                    .is_some_and(|base| base.name() == c"NSResponder")
            })
            .filter(|class| {
                class
                    .instance_method(sel!(applicationWillTerminate:))
                    .is_some()
            })
            .ok_or(MacTerminationError::UnexpectedDelegate)?;
        let selector = sel!(applicationShouldTerminate:);
        if class.instance_method(selector).is_some() {
            return Err(MacTerminationError::AlreadyHandled);
        }
        WAKE.set(wake)
            .map_err(|_| MacTerminationError::AlreadyHandled)?;
        add_decision(class, selector)?;
        Ok(Self(main))
    }

    /// Check that AppKit is using the reviewed delegate before opening any workspace.
    pub fn verify(&self) -> Result<(), MacTerminationError> {
        let delegate = NSApplication::sharedApplication(self.0)
            .delegate()
            .ok_or(MacTerminationError::UnexpectedDelegate)?;
        let object: &AnyObject = (*delegate).as_ref();
        if object.class().name() != c"GPUIApplicationDelegate" {
            return Err(MacTerminationError::UnexpectedDelegate);
        }
        object
            .class()
            .verify_sel::<(*mut AnyObject,), Reply>(sel!(applicationShouldTerminate:))
            .map_err(|_| MacTerminationError::InvalidMethod)
    }

    /// Allow one termination immediately before the application's final quit
    /// call, after cleanup or when startup failed before opening a workspace.
    pub fn allow_next_termination(&self) {
        PERMIT.store(true, Ordering::Release);
    }
}

fn decision(permit: &AtomicBool, wake: impl FnOnce()) -> Reply {
    if permit.swap(false, Ordering::AcqRel) {
        return Reply::TerminateNow;
    }
    wake();
    Reply::TerminateCancel
}

type TerminationMethod = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Reply;

extern "C-unwind" fn should_terminate(
    _delegate: *mut AnyObject,
    _selector: Sel,
    _sender: *mut AnyObject,
) -> Reply {
    // A background caller cannot consume a main-thread approval. Do not let
    // panics cross the native callback boundary.
    std::panic::catch_unwind(|| {
        if MainThreadMarker::new().is_none() {
            return Reply::TerminateCancel;
        }
        decision(&PERMIT, || {
            if let Some(wake) = WAKE.get() {
                wake();
            }
        })
    })
    .unwrap_or(Reply::TerminateCancel)
}

#[allow(unsafe_code)]
fn add_decision(class: &'static AnyClass, selector: Sel) -> Result<(), MacTerminationError> {
    let protocol =
        AnyProtocol::get(c"NSApplicationDelegate").ok_or(MacTerminationError::InvalidMethod)?;
    // SAFETY: Both handles come from the Objective-C runtime. Ask AppKit for
    // the optional instance method's encoding, including the native word size.
    let description =
        unsafe { ffi::protocol_getMethodDescription(protocol, selector, Bool::NO, Bool::YES) };
    if description.name != Some(selector) || description.types.is_null() {
        return Err(MacTerminationError::InvalidMethod);
    }
    // SAFETY: An IMP is a type-erased Objective-C method pointer. This exact
    // selector takes self, _cmd and one object pointer and returns the AppKit
    // NSUInteger-backed reply. We neither dereference nor retain the arguments.
    let implementation = unsafe { std::mem::transmute::<TerminationMethod, Imp>(should_terminate) };
    // SAFETY: The app is on its main thread, before the delegate is created.
    // All inputs live for the process. class_addMethod cannot replace a method
    // on this class. The caller also excluded inherited implementations.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            implementation,
            description.types,
        )
    };
    if !added.as_bool() {
        return Err(MacTerminationError::AlreadyHandled);
    }
    class
        .verify_sel::<(*mut AnyObject,), Reply>(selector)
        .map_err(|_| MacTerminationError::InvalidMethod)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_an_explicit_final_permit_allows_one_termination() {
        let permit = AtomicBool::new(false);
        let requested = Cell::new(0);
        let next = || decision(&permit, || requested.set(requested.get() + 1));
        assert_eq!(next(), Reply::TerminateCancel);
        assert_eq!(next(), Reply::TerminateCancel);
        assert_eq!(requested.get(), 2);

        permit.store(true, Ordering::Release);
        permit.store(true, Ordering::Release);
        assert_eq!(next(), Reply::TerminateNow);
        assert_eq!(requested.get(), 2);
        assert_eq!(next(), Reply::TerminateCancel);
        assert_eq!(requested.get(), 3);
    }

    #[test]
    fn requesting_another_review_never_approves_the_current_request() {
        let permit = AtomicBool::new(false);
        let result = decision(&permit, || permit.store(true, Ordering::Release));
        assert_eq!(result, Reply::TerminateCancel);
        assert_eq!(decision(&permit, || {}), Reply::TerminateNow);
        assert_eq!(decision(&permit, || {}), Reply::TerminateCancel);
    }
}
