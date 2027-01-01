//! シグナルの番号と、既定の動作。

/// シグナル。番号は 1 から 64。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[flux_rs::refined_by(number: int)]
#[flux_rs::invariant(1 <= number && number <= 64)]
pub struct Signal(#[flux_rs::field(u8[number])] u8);

/// 既定の動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultAction {
    /// 終わらせる (コアを出すものも)。
    Ends,
    /// 捨てる。
    Ignored,
    /// 止める。
    Stops,
}

impl Signal {
    /// 不正な命令 (SIGILL)。
    pub const ILLEGAL_INSTRUCTION: Signal = Signal(4);
    /// ブレークポイントか単一ステップ (SIGTRAP)。
    pub const TRAP: Signal = Signal(5);
    /// 揃っていない番地 (Arm64 の SIGBUS)。
    pub const BUS: Signal = Signal(7);
    /// 計算の例外 (整数の割り算、x87、SSE の SIGFPE)。
    pub const FLOATING_POINT: Signal = Signal(8);
    /// 端末が切れた (SIGHUP)。
    pub const HANG_UP: Signal = Signal(1);
    /// SIGKILL。
    pub const KILL: Signal = Signal(9);
    /// SIGALRM。
    pub const ALARM: Signal = Signal(14);
    /// 触れられない番地か、許されない命令 (SIGSEGV)。
    pub const SEGMENTATION: Signal = Signal(11);
    /// 読む側の無いパイプへの書き込み (SIGPIPE)。
    pub const PIPE: Signal = Signal(13);
    /// CPU の時間の上限を超えた (SIGXCPU)。
    pub const CPU_TIME_LIMIT: Signal = Signal(24);
    /// ファイルの大きさの上限を超える書き込み (SIGXFSZ)。
    pub const FILE_SIZE: Signal = Signal(25);
    /// 子が終わった (SIGCHLD)。
    pub const CHILD: Signal = Signal(17);
    /// 止まったプロセスを続ける (SIGCONT)。
    pub const CONTINUE: Signal = Signal(18);
    /// 止める (SIGSTOP)。
    pub const STOP: Signal = Signal(19);
    /// 存在しないシステムコール (SIGSYS)。
    pub const SYSTEM_CALL: Signal = Signal(31);
    /// この番号からは実時間シグナルで、送った数だけ配る。
    pub const REALTIME: Signal = Signal(32);

    /// 番号 `number` のシグナル。
    ///
    /// # 契約
    /// - 拒む: 1 から 64 の他なら `None`
    /// - 後: 番号が `number` のシグナル @test(sake-linux-core signal::tests::numbers_are_from_1_to_64)
    #[must_use]
    pub const fn numbered(number: u32) -> Option<Signal> {
        let [low, ..] = number.to_le_bytes();
        if number <= 64 && 1 <= low && low <= 64 { Some(Signal(low)) } else { None }
    }

    /// 番号。
    #[must_use]
    #[flux_rs::spec(fn(Signal[@n]) -> u8[n])]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// シグナルの並び (番号 1 が最下位) の中の、このシグナルのビット。
    #[must_use]
    pub const fn bit(self) -> u64 {
        1_u64.wrapping_shl(u32::from_le_bytes([self.0, 0, 0, 0]).wrapping_sub(1))
    }

    /// 既定の動作。
    #[must_use]
    pub const fn default_action(self) -> DefaultAction {
        match self.0 {
            17 | 18 | 23 | 28 => DefaultAction::Ignored,
            19..=22 => DefaultAction::Stops,
            _ => DefaultAction::Ends,
        }
    }
}

#[cfg(test)]
mod tests;
