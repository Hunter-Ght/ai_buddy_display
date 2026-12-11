//! A turn ending is not the task being done. When an agent stops, it may be asking you
//! something, leaving work running in the background, stopping halfway through its own plan, or
//! answering a quick question. Only the real finish gets "完成", the card, the seal and the chime.
//!
//! The rule, in order:
//! 1. **bg** — background work is still going (the agent comes back by itself): still running.
//! 2. **turn** — the last reply asks you something or asks you to do something: "轮到你了".
//! 3. **paused** — a checklist step is still marked in progress: it stopped in the middle.
//! 4. **reply** — a quick turn (under `QUICK_SECS`) that changed no files: quietly "已回复".
//! 5. **done** — everything else: the work is finished.
//!
//! "reply" becomes "done" when the turn's file changes come in (see `changes`).

use crate::models::TaskSteps;

/// A turn shorter than this with no file changes is a quick answer, not a finished task.
pub const QUICK_SECS: i64 = 120;
/// "轮到你了" with no answer for this long settles into a quiet "已回复" (an optional question
/// left unanswered must not hold the speaker forever).
pub const TURN_STALE_SECS: i64 = 30 * 60;
/// "后台还在跑" with no news for this long: the agent didn't come back, so it is over.
pub const BG_STALE_SECS: i64 = 45 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Background,
    Turn,
    Paused,
    Reply,
    Done,
}

impl Outcome {
    pub fn key(self) -> &'static str {
        match self {
            Outcome::Background => "bg",
            Outcome::Turn => "turn",
            Outcome::Paused => "paused",
            Outcome::Reply => "reply",
            Outcome::Done => "done",
        }
    }

    /// Ends quietly: kept in the list as already seen, no card, no chime, not counted as done.
    pub fn quiet(self) -> bool {
        matches!(self, Outcome::Paused | Outcome::Reply)
    }
}

/// Whether a stored outcome key counts as a real finish (older saves have none: they do).
pub fn is_real_done(key: &str) -> bool {
    matches!(key, "" | "done")
}

pub fn classify(asks: Option<&str>, background: bool, steps: Option<&TaskSteps>, turn_secs: i64) -> Outcome {
    if background {
        Outcome::Background
    } else if asks.is_some() {
        Outcome::Turn
    } else if steps.map_or(false, |s| s.doing && s.done < s.total) {
        Outcome::Paused
    } else if turn_secs < QUICK_SECS {
        Outcome::Reply
    } else {
        Outcome::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(done: u32, total: u32, doing: bool) -> TaskSteps {
        TaskSteps { done, total, current: String::new(), doing }
    }

    #[test]
    fn only_a_real_finish_is_done() {
        assert_eq!(classify(None, false, None, 600), Outcome::Done);
        assert_eq!(classify(None, false, Some(&steps(5, 5, false)), 600), Outcome::Done);
        // Pending steps alone are a backlog, not a stop in the middle.
        assert_eq!(classify(None, false, Some(&steps(3, 5, false)), 600), Outcome::Done);
        assert_eq!(classify(None, false, Some(&steps(3, 5, true)), 600), Outcome::Paused);
        assert_eq!(classify(Some("插好了告诉我"), false, None, 600), Outcome::Turn);
        assert_eq!(classify(Some("插好了告诉我"), true, None, 600), Outcome::Background);
        assert_eq!(classify(None, false, None, 30), Outcome::Reply);
        assert!(is_real_done("") && is_real_done("done") && !is_real_done("reply"));
    }
}
