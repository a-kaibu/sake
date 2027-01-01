//! Itanium の C++ ABI の 2 段の巻き戻し (libunwind の `_Unwind_RaiseException` と `_Unwind_Resume` の進め方)。
//! 枠をたどるのは呼ぶ側で、ここは personality に何を尋ね、答えで次に何をするかを決める。

/// `_Unwind_Reason_Code`。
pub mod reason {
    /// 2 段目の誤り。
    pub const FATAL_PHASE2: u32 = 2;
    /// 1 段目の誤り。
    pub const FATAL_PHASE1: u32 = 3;
    /// 積み重ねの終わりまで受ける枠が無い。
    pub const END_OF_STACK: u32 = 5;
    /// この枠が受ける。
    pub const HANDLER_FOUND: u32 = 6;
    /// この枠の着地へ移る。
    pub const INSTALL_CONTEXT: u32 = 7;
    /// 次の枠へ。
    pub const CONTINUE_UNWIND: u32 = 8;
}

/// `_Unwind_Action`。
const SEARCH: u32 = 1;
const CLEANUP: u32 = 2;
const HANDLER_FRAME: u32 = 4;

/// 巻き戻しの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 受ける枠を探す。
    Search,
    /// 後片付けをしながら、`handler` の枠 (rsp の値) まで戻る。
    Cleanup {
        /// 受ける枠の rsp。
        handler: u64,
    },
}

/// personality の答えの後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 呼んだ側の枠へ。
    Caller,
    /// 受ける枠が決まった。始めの枠から 2 段目をする。
    Restart(Phase),
    /// この枠の着地へ移る。
    Install,
    /// この理由で失敗する。
    Fail(u32),
    /// libunwind がプロセスを止める。
    Abort,
}

impl Phase {
    /// rsp が `frame` の枠の personality に渡す `_Unwind_Action`。
    ///
    /// # 契約
    /// - 後: 1 段目は SEARCH、2 段目は CLEANUP で、受ける枠だけ HANDLER_FRAME も @test(two_phases_follow_the_recursive_model)
    #[must_use]
    pub const fn actions(self, frame: u64) -> u32 {
        match self {
            Phase::Search => SEARCH,
            Phase::Cleanup { handler } if handler == frame => CLEANUP | HANDLER_FRAME,
            Phase::Cleanup { .. } => CLEANUP,
        }
    }

    /// rsp が `frame` の枠の personality が `answer` を返した。
    ///
    /// # 契約
    /// - 後: libunwind と同じ次の一歩 @test(two_phases_follow_the_recursive_model)
    #[must_use]
    pub const fn answered(self, frame: u64, answer: u32) -> Next {
        match (self, answer) {
            (Phase::Search, reason::HANDLER_FOUND) => Next::Restart(Phase::Cleanup { handler: frame }),
            (Phase::Search, reason::CONTINUE_UNWIND) => Next::Caller,
            (Phase::Search, _) => Next::Fail(reason::FATAL_PHASE1),
            (Phase::Cleanup { .. }, reason::INSTALL_CONTEXT) => Next::Install,
            // (1 段目で受けると言った枠が通り過ぎさせると、libunwind は止める)
            (Phase::Cleanup { handler }, reason::CONTINUE_UNWIND) if handler == frame => Next::Abort,
            (Phase::Cleanup { .. }, reason::CONTINUE_UNWIND) => Next::Caller,
            (Phase::Cleanup { .. }, _) => Next::Fail(reason::FATAL_PHASE2),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// 一つの枠の personality の振る舞い。
    #[derive(Clone, Copy, Debug)]
    struct Frame {
        catches: bool,
        cleans: bool,
    }

    /// 呼び出しの記録 (枠の番号と `_Unwind_Action`) と結末。
    type Story = (Vec<(usize, u32)>, Option<usize>);

    /// ABI の述べる流れ: 受ける枠を探し、そこまでの後片付けの最初の着地へ移る。
    fn model(frames: &[Frame]) -> Story {
        let mut calls = Vec::new();
        for (at, frame) in frames.iter().enumerate() {
            calls.push((at, 1));
            if !frame.catches {
                continue;
            }
            for (inner, passed) in frames.iter().enumerate().take(at.saturating_add(1)) {
                calls.push((inner, if inner == at { 6 } else { 2 }));
                if inner == at || passed.cleans {
                    return (calls, Some(inner));
                }
            }
        }
        (calls, None)
    }

    fn driven(frames: &[Frame]) -> Story {
        let mut calls = Vec::new();
        let (mut phase, mut at) = (Phase::Search, 0);
        while let Some(frame) = frames.get(at) {
            let sp = u64::try_from(at).unwrap();
            let actions = phase.actions(sp);
            calls.push((at, actions));
            let answer = match phase {
                Phase::Search if frame.catches => reason::HANDLER_FOUND,
                Phase::Cleanup { handler } if frame.cleans || handler == sp => reason::INSTALL_CONTEXT,
                Phase::Search | Phase::Cleanup { .. } => reason::CONTINUE_UNWIND,
            };
            match phase.answered(sp, answer) {
                Next::Caller => at = at.saturating_add(1),
                Next::Restart(next) => (phase, at) = (next, 0),
                Next::Install => return (calls, Some(at)),
                Next::Fail(_) | Next::Abort => break,
            }
        }
        (calls, None)
    }

    proptest! {
        #[test]
        fn two_phases_follow_the_recursive_model(frames in prop::collection::vec((any::<bool>(), any::<bool>()).prop_map(|(catches, cleans)| Frame { catches, cleans }), 0..8), sp: u64, answer in 0u32..10) {
            prop_assert_eq!(driven(&frames), model(&frames));
            // (扱わない答えは失敗になり、受けると言った枠は通り過ぎさせない)
            if answer != 6 && answer != 8 {
                prop_assert_eq!(Phase::Search.answered(sp, answer), Next::Fail(3));
            }
            prop_assert_eq!(Phase::Cleanup { handler: sp }.answered(sp, 8), Next::Abort);
        }
    }
}
