//! `ptrace` が読み書きする、一つのスレッドの CPU。

use sake_linux_core::ptrace::hardware::Hardware;
use sake_linux_core::userns::{Global, Ids};
use sake_linux_core::ptrace::{Layout, Regset, Stop};
use sake_linux_core::signals::siginfo;

use crate::abi::Abi;
use crate::errno::Errno;
use super::i386;

use crate::calls::Request;
use crate::signals::Cause;

/// システムコールの後の一命令ごとの停止の si_code。
const AFTER_CALL: u32 = 1;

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

/// (置く値, 今の値) の並び `words` のうち替わる欄を順に `put` で置く。置けない欄で EIO (手前の欄は替わったまま)。
pub(crate) fn each_changed<T: PartialEq>(words: impl Iterator<Item = (T, T)>, mut put: impl FnMut(usize, T) -> bool) -> Result<(), Errno> {
    for (at, (value, held)) in words.enumerate() {
        if value != held && !put(at, value) {
            return Err(Errno::Io);
        }
    }
    Ok(())
}

/// asm-generic の `siginfo` の並び (x86-64 と Arm64)。
pub(crate) fn asm_generic_information(number: u32, cause: Cause, users: Ids) -> Vec<u8> {
    let [low, ..] = number.to_le_bytes();
    siginfo::info(low, cause, users).to_vec()
}

/// 実行ファイルの種類 `abi` の `siginfo` の並び。
pub(crate) fn information(abi: Abi, number: u8, cause: Cause, users: Ids) -> Vec<u8> {
    match abi {
        Abi::I386 => i386::information(number, cause, users),
        Abi::Arm64 | Abi::X64 => siginfo::info(number, cause, users).to_vec(),
    }
}

/// 追う側が扱える CPU の状態。
pub trait Debuggee {
    /// レジスタにある、次に行う呼び出し。追う側が番号を -1 にしていれば `None`。
    fn call(&self) -> Option<Request>;

    /// 呼び出しの入りで止まるときの状態 (答えのレジスタは -ENOSYS) にする。
    fn enter_call(&mut self);

    /// x86 のデバッグレジスタ。持たない CPU は `None`。
    fn hardware(&mut self) -> Option<&mut Hardware>;

    /// ハードウェアのブレークポイントと監視点を捨てる (作った子は持たない)。
    fn forget_hardware(&mut self);

    /// 行わない呼び出しのレジスタを、呼ぶ前の値に戻す (Linux の `syscall_rollback`)。
    fn rollback(&mut self);

    /// `PTRACE_GETREGS` の並び (`struct user_regs_struct`)。
    fn registers(&self) -> Vec<u8>;

    /// `PTRACE_SETREGS` の並びにする。x86 の置けないセレクタは EIO (手前の欄は替わったまま)、Arm64 の利用者の状態でない
    /// pstate は何も変えずに EINVAL。
    fn set_registers(&mut self, bytes: &[u8]) -> Result<(), Errno>;

    /// PEEKUSER と POKEUSER の位置 `offset` (語の幅の倍数) にあるもの。
    fn user_field(&self, offset: u64) -> UserField;

    /// 次に実行する命令の番地。
    fn pointer(&self) -> u64;

    /// 一般でない組 `set` の像。この CPU に無い組は `None`。
    fn image(&self, set: Regset) -> Option<Vec<u8>>;

    /// 一般でない組 `set` を像 `bytes` (長さは `image` と同じ) にする。この CPU に無い組は `None`。置けない値は、何も変えずに
    /// その失敗。
    fn set_image(&mut self, set: Regset, bytes: &[u8]) -> Option<Result<(), Errno>>;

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

    /// `stop` の停止に入る。追う側が再開する (`step`) まで、一命令ごとの実行はしない。
    fn halting(&mut self, stop: Stop);

    /// シグナルの処理 (Linux の `do_signal`) に入る。Arm64 はここで、中断した呼び出しをやり直す状態に戻してから止まる。
    fn signalling(&mut self);

    /// システムコールの後の一命令ごとの停止に入る。その原因を返す。`thread` は止まるスレッド、`user` はその利用者。
    fn stepped_call(&mut self, thread: sake_linux_core::pidns::Shown, user: Global) -> Cause {
        Cause::Trapped { code: AFTER_CALL, process: thread, user }
    }

    /// 中断した呼び出しの答えがレジスタにあれば、その種類。
    fn interrupted(&self) -> Option<Interrupted>;

    /// 同じ番号の呼び出しの命令に戻る。
    fn call_again(&mut self);

    /// `restart_syscall` を呼ぶ命令に戻る。
    fn call_rest(&mut self);

    /// 中断した呼び出しを、EINTR で終える。
    fn call_failed(&mut self);

    /// 実行するファイルを入れ替えた呼び出しから戻る状態にする。
    fn executed(&mut self);

    /// 直前の命令の例外の原因。
    fn fault(&self) -> Cause;

    /// `siginfo` の並び。`number` はシグナルの番号。
    fn information(&self, number: u32, cause: Cause, users: Ids) -> Vec<u8>;
}
