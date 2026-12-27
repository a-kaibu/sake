//! シグナルと、自分へ送ったときの既定の動き。

use sake_num::{Absent, OrAbsent as _};

/// プロセスを終わらせるシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// 端末が切れた (SIGHUP)。
    Hangup,
    /// 割り込み (SIGINT)。
    Interrupt,
    /// 終了の要求とコアの書き出し (SIGQUIT)。
    Quit,
    /// 不正な命令 (SIGILL)。
    IllegalInstruction,
    /// ブレークポイントか単一ステップ (SIGTRAP)。
    Trap,
    /// プロセスが自分を終わらせた (SIGABRT)。
    Abort,
    /// エミュレーションの罠 (SIGEMT)。
    Emulation,
    /// 計算の例外 (SIGFPE)。
    FloatingPoint,
    /// 必ず終わらせる (SIGKILL)。始められなかったときも。
    Kill,
    /// 番地はあるが、許されていない (SIGBUS)。
    Bus,
    /// 何も無い番地か、許されない命令 (SIGSEGV)。
    Segmentation,
    /// 無いシステムコール (SIGSYS)。
    BadCall,
    /// 読み手の閉じた出力へ書いた (SIGPIPE)。動作を替える呼び出し (sigaction など) は扱わずに止めるので、既定の「終わる」になる。
    Pipe,
    /// 時計の知らせ (SIGALRM)。
    Alarm,
    /// 終了の要求 (SIGTERM)。
    Terminate,
    /// CPU の時間の上限 (SIGXCPU)。
    CpuLimit,
    /// ファイルの大きさの上限 (SIGXFSZ)。
    FileLimit,
    /// 仮想の時計の知らせ (SIGVTALRM)。
    VirtualAlarm,
    /// 測定の時計の知らせ (SIGPROF)。
    Profile,
    /// 利用者の決める一つめ (SIGUSR1)。
    User1,
    /// 利用者の決める二つめ (SIGUSR2)。
    User2,
}

impl Signal {
    /// 終わらせるシグナルの全て。
    pub const ALL: [Signal; 21] = [
        Signal::Hangup,
        Signal::Interrupt,
        Signal::Quit,
        Signal::IllegalInstruction,
        Signal::Trap,
        Signal::Abort,
        Signal::Emulation,
        Signal::FloatingPoint,
        Signal::Kill,
        Signal::Bus,
        Signal::Segmentation,
        Signal::BadCall,
        Signal::Pipe,
        Signal::Alarm,
        Signal::Terminate,
        Signal::CpuLimit,
        Signal::FileLimit,
        Signal::VirtualAlarm,
        Signal::Profile,
        Signal::User1,
        Signal::User2,
    ];

    /// macOS での番号。
    ///
    /// # 契約
    /// - 後: 番号 @test(every_number_has_one_action)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: 0 < v && v < 32})]
    pub const fn number(self) -> u8 {
        match self {
            Signal::Hangup => 1,
            Signal::Interrupt => 2,
            Signal::Quit => 3,
            Signal::IllegalInstruction => 4,
            Signal::Trap => 5,
            Signal::Abort => 6,
            Signal::Emulation => 7,
            Signal::FloatingPoint => 8,
            Signal::Kill => 9,
            Signal::Bus => 10,
            Signal::Segmentation => 11,
            Signal::BadCall => 12,
            Signal::Pipe => 13,
            Signal::Alarm => 14,
            Signal::Terminate => 15,
            Signal::CpuLimit => 24,
            Signal::FileLimit => 25,
            Signal::VirtualAlarm => 26,
            Signal::Profile => 27,
            Signal::User1 => 30,
            Signal::User2 => 31,
        }
    }
}

/// 自分へ送った番号の、動作を替えていないときの起こること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// 何も起きずに戻る (0 と、既定が無視か再開のもの)。
    Dropped,
    /// プロセスが終わる。
    Ends(Signal),
    /// プロセスが止まる (SIGSTOP・SIGTSTP・SIGTTIN・SIGTTOU)。
    Stops,
    /// 無い番号 (EINVAL)。
    Invalid,
}

/// 番号 `number` を自分へ送ったときの起こること。
///
/// # 契約
/// - 後: macOS の既定の動き @test(every_number_has_one_action)
#[must_use]
pub fn sent(number: i32) -> Sent {
    match number {
        0 | 16 | 19 | 20 | 23 | 28 | 29 => Sent::Dropped,
        17 | 18 | 21 | 22 => Sent::Stops,
        other => Signal::ALL.into_iter().find(|signal| i32::from(signal.number()) == other).map(Sent::Ends).absent(Absent::NotFound, Sent::Invalid),
    }
}

#[cfg(test)]
mod tests;
