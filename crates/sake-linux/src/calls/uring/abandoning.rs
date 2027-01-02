//! 終わったスレッドの残した鎖と、取り消した答え。

use sake_linux_core::uring::Completion;

use crate::errno::Errno;

use super::chain::{Link, Step, tagged};
use super::perform::negative;
use super::state::Instance;

impl Instance {
    /// 終わったスレッドの鎖の残りは、取り消した答えにする。
    pub(super) fn abandon(&mut self, alive: &impl Fn(u32) -> bool) -> bool {
        let mut left = false;
        for step in &mut self.ready {
            if let Step::Run { links, thread } = step
                && !alive(*thread)
            {
                *step = Step::Post(canceled(links, false));
                left = true;
            }
        }
        self.abandon_held(alive);
        left
    }

}

/// 取り消した要求の答え。`silent` なら置かない。
pub(super) fn canceled(links: &[Link], silent: bool) -> Vec<Completion> {
    let answer = |user_data| Completion { user_data, result: negative(Errno::Canceled), flags: 0, chain: None, hidden: silent };
    let mut answers = Vec::with_capacity(links.len());
    for link in links {
        answers.push(answer(tagged(&link.verdict).0));
        answers.extend(link.watched().map(|guard| answer(guard.user_data)));
    }
    answers
}

/// 出したスレッドの無い鎖を始めようとした答え。先頭は `EFAULT`、連なる後ろは取り消し。
pub(super) fn orphaned(links: &[Link]) -> Vec<Completion> {
    let mut answers = canceled(links, false);
    if let Some(first) = answers.first_mut() {
        first.result = negative(Errno::BadAddress);
    }
    answers
}
