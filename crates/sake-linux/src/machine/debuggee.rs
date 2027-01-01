//! `ptrace` が読み書きする、一つのスレッドの CPU。

use sake_linux_core::userns::Ids;
use sake_linux_core::ptrace::Layout;

use crate::calls::Request;
use crate::signals::Cause;

/// 中断した呼び出しの、カーネルの中だけの答え。利用者の命令には戻らず、追う側だけが見る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interrupted {
    /// 関数が受けるなら `SA_RESTART` のときだけ、他はいつもやり直す (ERESTARTSYS)。
    Restart,
    /// 関数が受けなければやり直す (ERESTARTNOHAND)。
    Unhandled,
    /// 関数が受けなければ、残りの時間を `restart_syscall` で待つ (ERESTART_RESTARTBLOCK)。
    Block,
}

impl Interrupted {
    /// 戻す答えのレジスタの値。
    #[must_use]
    pub const fn value(self) -> u64 {
        match self {
            Interrupted::Restart => 512_u64.wrapping_neg(),
            Interrupted::Unhandled => 514_u64.wrapping_neg(),
            Interrupted::Block => 516_u64.wrapping_neg(),
        }
    }
}

/// `struct user` の中の位置にあるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserField {
    /// レジスタ (`PTRACE_GETREGS` の並びの中)。
    Register,
    /// 読めば 0 で、書いても捨てる欄。
    Unused,
    /// 読めば 0 で、書くと EIO の欄。
    ReadOnly,
    /// デバッグレジスタ。
    Debug,
    /// 欄の外。
    Outside,
}

/// 位置と値の組 `entries` を並べた `N` 語。挙げない位置は 0。
pub(crate) fn placed<T: Copy + Default, const N: usize>(entries: impl IntoIterator<Item = (usize, T)>) -> [T; N] {
    let mut words = [T::default(); N];
    for (at, value) in entries {
        if let Some(word) = words.get_mut(at) {
            *word = value;
        }
    }
    words
}

/// 追う側が扱える CPU の状態。
pub trait Debuggee {
    /// レジスタにある、次に行う呼び出し。追う側が番号を -1 にしていれば `None`。
    fn call(&self) -> Option<Request>;

    /// 呼び出しの入りで止まるときの状態 (答えのレジスタは -ENOSYS) にする。
    fn enter_call(&mut self);

    /// `PTRACE_GETREGS` の並び (`struct user_regs_struct`)。
    fn registers(&self) -> Vec<u8>;

    /// `PTRACE_SETREGS` の並びにする。置けないセレクタがあれば、何も変えずに偽。
    fn set_registers(&mut self, bytes: &[u8]) -> bool;

    /// PEEKUSER と POKEUSER の位置 `offset` (語の幅の倍数) にあるもの。
    fn user_field(&self, offset: u64) -> UserField;

    /// 次に実行する命令の番地。
    fn pointer(&self) -> u64;

    /// x87 の FNSAVE の形 (108 バイト)。
    fn floats(&self) -> Vec<u8>;

    /// x87 を FNSAVE の形の像にする。像の長さが違えば偽。
    fn set_floats(&mut self, bytes: &[u8]) -> bool;

    /// x87 と SSE の FXSAVE の形 (512 バイト)。
    fn extended(&self) -> Vec<u8>;

    /// x87 と SSE を FXSAVE の形の像にする。像の長さが違うか、MXCSR の予約のビットがあれば、何も変えずに偽。
    fn set_extended(&mut self, bytes: &[u8]) -> bool;

    /// CPU の形。
    fn layout(&self) -> Layout;

    /// 呼び出しの番号 (`orig_eax` を符号を広げたもの)。
    fn number(&self) -> u64;

    /// 呼び出しの引数のレジスタ。
    fn arguments(&self) -> [u64; 6];

    /// 戻り値のレジスタ (符号を広げたもの)。
    fn result(&self) -> i64;

    /// スタックポインタ。
    fn stack(&self) -> u64;

    /// 一命令ごとに止まるかを決める。止まるなら `next` は次の命令の始めのバイト。
    fn step(&mut self, next: Option<&[u8]>);

    /// 中断した呼び出しの答えがレジスタにあれば、その種類。
    fn interrupted(&self) -> Option<Interrupted>;

    /// 同じ番号の呼び出しの命令に戻る。
    fn call_again(&mut self);

    /// `restart_syscall` を呼ぶ命令に戻る。
    fn call_rest(&mut self);

    /// 実行するファイルを入れ替えた呼び出しから戻る状態にする。
    fn executed(&mut self);

    /// 直前の命令の例外の原因。
    fn fault(&self) -> Cause;

    /// `siginfo` の並び。`number` はシグナルの番号。
    fn information(&self, number: u32, cause: Cause, users: Ids) -> Vec<u8>;
}
