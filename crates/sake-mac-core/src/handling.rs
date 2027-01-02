//! シグナルの扱い: sigaction の表、スレッドごとのマスク・届いて待つ集まり・別のスタックと、呼び出しの答え
//! (macOS 26 Intel、kikizake の組 dynamic の `signal_*`・`fault_*`)。
//!
//! 届いたシグナルをどうするかは [`deliver`]、ハンドラに渡すスタックの形は [`frame`]。

use sake_num::{Absent, OrAbsent as _};

pub mod deliver;
pub mod frame;

/// errno: 許されない (EPERM)。
pub const NOT_PERMITTED: u8 = 1;
/// errno: 足りない (ENOMEM)。
pub const NO_MEMORY: u8 = 12;
/// errno: 引数が誤り (EINVAL)。
pub const INVALID: u8 = 22;

/// 動作の欄の値: 既定の動作 (`SIG_DFL`)。
pub const DEFAULT: u64 = 0;
/// 動作の欄の値: 捨てる (`SIG_IGN`)。
pub const IGNORE: u64 = 1;

/// 別のスタックで呼ぶ。
pub const ON_STACK: u32 = 0x01;
/// 中断した呼び出しをやり直す。
pub const RESTART: u32 = 0x02;
/// 一度呼んだら既定へ戻す。
pub const RESET_HANDLER: u32 = 0x04;
/// 子の停止を知らせない (SIGCHLD)。
const NO_CHILD_STOP: u32 = 0x08;
/// 呼んでいる間も同じ番号を止めない。
pub const NO_DEFER: u32 = 0x10;
/// 子をゾンビにしない (SIGCHLD)。
const NO_CHILD_WAIT: u32 = 0x20;
/// ハンドラに三つの引数を渡す。
pub const SIGINFO: u32 = 0x40;

/// 別のスタックの状態: 使っている。
pub const STACK_ON: u32 = 0x01;
/// 別のスタックの状態: 使わない。
pub const STACK_DISABLED: u32 = 0x04;
/// 別のスタックの小さすぎない大きさ (`MINSIGSTKSZ`)。
pub const SMALLEST_STACK: u64 = 32_768;

/// 番号 1 から 31 のシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number(u8);

impl Number {
    /// 番号 `number` のシグナル。無い番号は `None`。
    ///
    /// # 契約
    /// - 後: 1 から 31 だけを持つ @test(only_the_numbers_of_signals)
    #[must_use]
    pub const fn new(number: i32) -> Option<Number> {
        match number {
            1..=31 => Some(Number(number.to_le_bytes()[0])),
            _ => None,
        }
    }

    /// 番号。
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// 集まりの中のビット。
    #[must_use]
    pub fn bit(self) -> u32 {
        1u32.wrapping_shl(u32::from(self.0.wrapping_sub(1)))
    }

    /// 止めることも受けることもできない番号 (SIGKILL と SIGSTOP)。
    #[must_use]
    pub const fn fixed(self) -> bool {
        matches!(self.0, 9 | 17)
    }
}

/// マスクに入れられない番号 (SIGKILL と SIGSTOP) を除いた集まり。
///
/// # 契約
/// - 後: 9 と 17 のビットが 0 で、他は同じ @test(a_mask_never_holds_kill_or_stop)
#[must_use]
pub const fn blockable(set: u32) -> u32 {
    set & !((1 << 8) | (1 << 16))
}

/// 一つの番号の動作 (`struct sigaction` の中身)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Action {
    /// ハンドラの番地、または [`DEFAULT`]・[`IGNORE`]。
    pub handler: u64,
    /// ハンドラを呼んでいる間に足して止める集まり。
    pub mask: u32,
    /// `sa_flags`。
    pub flags: u32,
}

/// 番号ごとの動作の表。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions([Action; 32]);

impl Actions {
    /// 番号の動作。
    #[must_use]
    pub fn action(&self, number: Number) -> Action {
        self.0.get(usize::from(number.get())).copied().absent(Absent::PastEnd, Action::default())
    }

    /// 番号の動作を置き換える。
    pub(crate) fn put(&mut self, number: Number, action: Action) {
        if let Some(slot) = self.0.get_mut(usize::from(number.get())) {
            *slot = action;
        }
    }

    /// 実行するファイルを替えたときの表: 捨てる番号は捨てたまま、ハンドラと `defaults` の番号は既定の動作に戻る。
    ///
    /// # 契約
    /// - 後: `defaults` に無い捨てる番号だけが [`IGNORE`] で、他は既定 @test(executing_resets_caught_signals)
    #[must_use]
    pub fn executed(&self, defaults: u32) -> Actions {
        let mut actions = Actions::default();
        for number in (1..=31).filter_map(Number::new) {
            if self.action(number).handler == IGNORE && defaults & number.bit() == 0 {
                actions.put(number, Action { handler: IGNORE, mask: 0, flags: 0 });
            }
        }
        actions
    }

    /// `sigaction(number, new, old)`。`old` に返す動作を返す。
    ///
    /// # 契約
    /// - 拒む: 無い番号、SIGKILL、SIGSTOP は、尋ねるだけでも EINVAL @test(what_sigaction_refuses)
    /// - 後: `old` は置き換える前の、マスクから SIGKILL と SIGSTOP を除き、旗は別のスタック・やり直し・止めない・三つの引数
    ///   (SIGCHLD では子の二つも) だけを残したもの @test(sigaction_reads_back_what_macos_keeps)
    pub fn change(&mut self, number: i32, new: Option<Action>) -> Result<Action, u8> {
        let number = Number::new(number).filter(|number| !number.fixed()).ok_or(INVALID)?;
        let old = self.action(number);
        if let Some(new) = new {
            self.put(number, Action { mask: blockable(new.mask), ..new });
        }
        let child = if number.get() == 20 { NO_CHILD_STOP | NO_CHILD_WAIT } else { 0 };
        Ok(Action { flags: old.flags & (ON_STACK | RESTART | NO_DEFER | SIGINFO | child), ..old })
    }
}

/// `sigaltstack` に渡す `stack_t`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    /// 一番低い番地。
    pub sp: u64,
    /// 大きさ。
    pub size: u64,
    /// 旗。
    pub flags: u32,
}

/// 別のスタック (`sigaltstack`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alternate {
    /// 一番低い番地。
    pub sp: u64,
    /// 大きさ。
    pub size: u64,
    /// 使わないように置いた。
    pub disabled: bool,
    /// ハンドラがこの上で動いている。
    pub on: bool,
}

impl Default for Alternate {
    fn default() -> Alternate {
        Alternate { sp: 0, size: 0, disabled: true, on: false }
    }
}

impl Alternate {
    /// `sigaltstack` の `old_ss` の `ss_flags`。
    #[must_use]
    pub const fn flags(self) -> u32 {
        if self.on {
            STACK_ON
        } else if self.disabled {
            STACK_DISABLED
        } else {
            0
        }
    }

    /// `sigaltstack` で置き換える。
    ///
    /// # 契約
    /// - 拒む: 上で動いていれば EPERM、`SS_DISABLE` のほかの旗は EINVAL、[`SMALLEST_STACK`] より小さければ
    ///   (使わないときも) ENOMEM。何も変えない @test(what_sigaltstack_refuses)
    pub const fn change(&mut self, offered: Offered) -> Result<(), u8> {
        let Offered { sp, size, flags } = offered;
        if self.on {
            return Err(NOT_PERMITTED);
        }
        if flags & !STACK_DISABLED != 0 {
            return Err(INVALID);
        }
        if size < SMALLEST_STACK {
            return Err(NO_MEMORY);
        }
        *self = Alternate { sp, size, disabled: flags != 0, on: false };
        Ok(())
    }
}

/// `sigaddset(set, signo)` の後の集まり。32 より大きい番号 (負の値は符号の無い大きな番号) は EINVAL で、0 は何も
/// 足さない。
///
/// # 契約
/// - 拒む: 32 より大きい番号は [`INVALID`] @test(a_signal_is_added_to_a_set_as_macos_did)
/// - 後: 番号のビットを足す (0 は足さない) @test(a_signal_is_added_to_a_set_as_macos_did)
///
/// # Errors
/// [`INVALID`]。
pub const fn added(set: u32, signo: i32) -> Result<u32, u8> {
    match signo.cast_unsigned() {
        0 => Ok(set),
        number @ 1..=32 => Ok(set | 1_u32.wrapping_shl(number.wrapping_sub(1))),
        _ => Err(INVALID),
    }
}

/// `sigprocmask` と `pthread_sigmask` に渡す変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// 1 (足す)・2 (外す)・3 (置き換える)。
    pub how: i32,
    /// 集まり。
    pub set: u32,
}

/// `old` を `change` で変えたマスク。
///
/// # 契約
/// - 拒む: `how` が 1 (足す)・2 (外す)・3 (置き換える) でなければ EINVAL @test(a_mask_never_holds_kill_or_stop)
/// - 後: SIGKILL と SIGSTOP は入らない @test(a_mask_never_holds_kill_or_stop)
pub const fn masked(old: u32, change: Change) -> Result<u32, u8> {
    let Change { how, set } = change;
    match how {
        1 => Ok(blockable(old | set)),
        2 => Ok(blockable(old & !set)),
        3 => Ok(blockable(set)),
        _ => Err(INVALID),
    }
}

#[cfg(test)]
mod tests;
