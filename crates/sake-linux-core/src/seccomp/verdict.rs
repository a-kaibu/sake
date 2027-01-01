//! 濾過の返す値。

/// 返す値の上の 16 ビット (SECCOMP_RET_ACTION_FULL)。
const ACTION: u32 = 0xffff_0000;
const KILL_PROCESS: u32 = 0x8000_0000;
const KILL_THREAD: u32 = 0;
const TRAP: u32 = 0x0003_0000;
const ERRNO: u32 = 0x0005_0000;
const NOTIFY: u32 = 0x7fc0_0000;
const TRACE: u32 = 0x7ff0_0000;
const LOG: u32 = 0x7ffc_0000;
const ALLOW: u32 = 0x7fff_0000;
/// errno の上限 (MAX_ERRNO)。
const MOST_ERRNO: u16 = 4095;

/// 濾過の返した値そのもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict(u32);

/// 値の意味する扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// プロセスを SIGSYS で終わらせる。
    KillProcess,
    /// 呼んだスレッドを SIGSYS で終わらせる。
    KillThread,
    /// 呼び出しを行わず、値を持つ SIGSYS を送る。
    Trap(u16),
    /// 呼び出しを行わず、この errno で断る。
    Errno(u16),
    /// 見張るプロセスに尋ねる。
    Notify,
    /// 追う側に値を知らせる。
    Trace(u16),
    /// 記録して行う。
    Log,
    /// 行う。
    Allow,
}

impl Verdict {
    /// 許す。
    pub const ALLOW: Verdict = Verdict(ALLOW);
    /// 起こらないはずの状態。許してしまわないように、プロセスを終わらせる (Linux の `seccomp_run_filters` と同じ)。
    pub(super) const BROKEN: Verdict = Verdict(KILL_PROCESS);

    /// 濾過の返した値。
    #[must_use]
    pub const fn new(value: u32) -> Verdict {
        Verdict(value)
    }

    /// `self` より `other` を先に扱うか。扱いの値を符号付きで比べ、小さい方が勝つ。
    const fn outranks(self, other: Verdict) -> bool {
        (self.0 & ACTION).cast_signed() < (other.0 & ACTION).cast_signed()
    }

    /// 新しい順に重ねた濾過の答えを一つにする。
    ///
    /// # 契約
    /// - 後: 扱いの一番厳しい答え。同じ扱いなら先 (新しい濾過) のもの @test(sake-linux-core seccomp::tests::the_strictest_answer_wins)
    #[must_use]
    pub fn strictest(answers: impl Iterator<Item = Verdict>) -> Verdict {
        answers.fold(Verdict::ALLOW, |best, answer| if answer.outranks(best) { answer } else { best })
    }

    /// 扱い。
    ///
    /// # 契約
    /// - 後: 知らない扱いはプロセスを終わらせる @test(sake-linux-core seccomp::tests::actions_are_decoded)
    #[must_use]
    pub fn action(self) -> Action {
        let [low, high, ..] = self.0.to_le_bytes();
        let data = u16::from_le_bytes([low, high]);
        match self.0 & ACTION {
            KILL_THREAD => Action::KillThread,
            TRAP => Action::Trap(data),
            ERRNO => Action::Errno(data.min(MOST_ERRNO)),
            NOTIFY => Action::Notify,
            TRACE => Action::Trace(data),
            LOG => Action::Log,
            ALLOW => Action::Allow,
            _ => Action::KillProcess,
        }
    }

    /// SECCOMP_GET_ACTION_AVAIL で尋ねた扱いを知っているか。
    ///
    /// # 契約
    /// - 後: 8 つの扱いの値そのものだけが真 @test(sake-linux-core seccomp::tests::actions_are_decoded)
    #[must_use]
    pub const fn known(value: u32) -> bool {
        matches!(value, KILL_PROCESS | KILL_THREAD | TRAP | ERRNO | NOTIFY | TRACE | LOG | ALLOW)
    }
}
