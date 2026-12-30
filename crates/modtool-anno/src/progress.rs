//! Live status of long steps (`outputFixer` of AssetSplit, `statusOut` of
//! CreateCache). The original programs wrote it to `bin\fixer.txt` and
//! `bin\cc.txt`; here the caller listens directly.

use std::cell::RefCell;

/// How far a step is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// `"ModTool: "` or `"Anno 1800: "` while mod folders are read.
    pub owner: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
}

type Listener = Box<dyn FnMut(Progress)>;

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

/// Run `work` and pass every status it reports on this thread to `listener`.
pub fn with_listener<T>(listener: impl FnMut(Progress) + 'static, work: impl FnOnce() -> T) -> T {
    /// Removes the listener even when `work` panics.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LISTENER.with_borrow_mut(|slot| *slot = None);
        }
    }
    LISTENER.with_borrow_mut(|slot| *slot = Some(Box::new(listener)));
    let _reset = Reset;
    work()
}

pub(crate) fn report(owner: &str, message: &str, current: usize, total: usize) {
    LISTENER.with_borrow_mut(|slot| {
        if let Some(listener) = slot {
            listener(Progress {
                owner: owner.to_owned(),
                message: message.to_owned(),
                current,
                total,
            });
        }
    });
}
