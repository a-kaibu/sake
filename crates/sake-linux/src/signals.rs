//! シグナルの設定: シグナルごとの動作 (rt_sigaction)、止めているシグナル (rt_sigprocmask)、別のスタック (sigaltstack)。

use crate::end::Signal;
use crate::errno::Errno;

/// シグナルの数 (番号は 1 から)。
const COUNT: usize = 64;
/// 止めることも動作を替えることもできないシグナル (SIGKILL と SIGSTOP) のビット。
const KERNEL_ONLY: u64 = 1 << 8 | 1 << 18;
/// 既定の動作 (SIG_DFL)。
const DEFAULT: u32 = 0;
/// 無視 (SIG_IGN)。
const IGNORE: u32 = 1;
/// カーネルが覚える動作の旗 (UAPI_SA_FLAGS)。他の旗は消える。
const ACTION_FLAGS: u32 = 0xDC00_0807;
/// 別のスタックの旗: その上で動いている (SS_ONSTACK)。
const ON_STACK: u32 = 1;
/// 別のスタックの旗: 使わない (SS_DISABLE)。
const DISABLED: u32 = 2;
/// 別のスタックの旗: 配るときに外す (SS_AUTODISARM)。
const AUTO_DISARM: u32 = 1 << 31;
/// 別のスタックの大きさの下限 (MINSIGSTKSZ)。
const SMALLEST_STACK: u32 = 2048;

/// 一つのシグナルの動作 (i386 の kernel_sigaction)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Action {
    /// 処理する関数か、既定 (0)・無視 (1)。
    handler: u32,
    /// 旗。
    flags: u32,
    /// 処理から戻る関数。
    restorer: u32,
    /// 処理の間に止めるシグナル。
    mask: u64,
}

impl Action {
    /// メモリの並びのバイト数。
    pub const RECORD: usize = 20;

    /// メモリの並びから読む。
    ///
    /// # 契約
    /// - 後: 関数・旗・戻る関数・止めるシグナルの、小さい順の並び @test(signal_calls_match_linux)
    #[must_use]
    #[flux_rs::spec(fn(&[u8; _]) -> Action)]
    pub const fn read(bytes: &[u8; Action::RECORD]) -> Action {
        let [h0, h1, h2, h3, f0, f1, f2, f3, r0, r1, r2, r3, m0, m1, m2, m3, m4, m5, m6, m7] = *bytes;
        Action {
            handler: u32::from_le_bytes([h0, h1, h2, h3]),
            flags: u32::from_le_bytes([f0, f1, f2, f3]),
            restorer: u32::from_le_bytes([r0, r1, r2, r3]),
            mask: u64::from_le_bytes([m0, m1, m2, m3, m4, m5, m6, m7]),
        }
    }

    /// メモリの並び。
    ///
    /// # 契約
    /// - 後: [`Action::read`] が同じ動作を読む並び @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 値はどのビットの組でも (並べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub fn bytes(self) -> Vec<u8> {
        let mut bytes: Vec<u8> = [self.handler, self.flags, self.restorer].into_iter().flat_map(u32::to_le_bytes).collect();
        bytes.extend(self.mask.to_le_bytes());
        bytes
    }
}

/// 別のスタック (i386 の stack_t)。大きさ 0 は、使わない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AltStack {
    /// 先頭。
    start: u32,
    /// 旗。
    flags: u32,
    /// バイト数。
    size: u32,
}

impl AltStack {
    /// メモリの並びのバイト数。
    pub const RECORD: usize = 12;

    /// メモリの並びから読む。
    ///
    /// # 契約
    /// - 後: 先頭・旗・バイト数の、小さい順の並び @test(signal_calls_match_linux)
    #[must_use]
    #[flux_rs::spec(fn(&[u8; _]) -> AltStack)]
    pub const fn read(bytes: &[u8; AltStack::RECORD]) -> AltStack {
        let [p0, p1, p2, p3, f0, f1, f2, f3, s0, s1, s2, s3] = *bytes;
        AltStack { start: u32::from_le_bytes([p0, p1, p2, p3]), flags: u32::from_le_bytes([f0, f1, f2, f3]), size: u32::from_le_bytes([s0, s1, s2, s3]) }
    }

    /// メモリの並び。
    ///
    /// # 契約
    /// - 後: [`AltStack::read`] が同じスタックを読む並び @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 値はどのビットの組でも (並べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub fn bytes(self) -> Vec<u8> {
        [self.start, self.flags, self.size].into_iter().flat_map(u32::to_le_bytes).collect()
    }

    /// スタックポインタ `pointer` がこのスタックの上にあるか。
    ///
    /// # 契約
    /// - 後: 配るときに外す旗が無く、`pointer` が先頭より上でバイト数以内なら `true` @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32) -> bool)]
    const fn holds(self, pointer: u32) -> bool {
        self.flags & AUTO_DISARM == 0 && pointer > self.start && pointer.wrapping_sub(self.start) <= self.size
    }
}

/// 止めているシグナルの替え方 (rt_sigprocmask の how)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 足す。
    Block,
    /// 外す。
    Unblock,
    /// 置き換える。
    Replace,
}

impl Change {
    /// 番号 `how` の替え方。
    ///
    /// # 契約
    /// - 拒む: 0 から 2 の他なら EINVAL
    /// - 後: 0 は足す、1 は外す、2 は置き換える @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(u32) -> Result<Change, Errno>)]
    pub const fn numbered(how: u32) -> Result<Change, Errno> {
        match how {
            0 => Ok(Change::Block),
            1 => Ok(Change::Unblock),
            2 => Ok(Change::Replace),
            _ => Err(Errno::Invalid),
        }
    }
}

/// シグナル `signal` の番号。
///
/// # 契約
/// - 後: i386 の Linux のシグナルの番号 @test(signal_calls_match_linux)
#[flux_rs::spec(fn(Signal) -> u8{v: 1 <= v && v <= 64})]
const fn number(signal: Signal) -> u8 {
    match signal {
        Signal::IllegalInstruction => 4,
        Signal::Trap => 5,
        Signal::FloatingPoint => 8,
        Signal::Segmentation => 11,
        Signal::Pipe => 13,
    }
}

/// 命令の失敗のシグナルが、プロセスに何をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// 終わらせる。
    Ends,
    /// ゲストの関数が処理する。
    Handled,
}

/// 自分に送ったシグナルが、プロセスに何をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// 終わらせる。
    Ends,
    /// 無視しているか、止めているので、続ける。
    Passed,
    /// ゲストの関数が処理する。
    Handled,
}

/// 一つのスレッドだけのプロセスの、シグナルの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signals {
    /// 番号 1 からの動作。
    actions: [Action; COUNT],
    /// 止めているシグナル。番号 1 が最下位のビット。
    blocked: u64,
    /// 別のスタック。
    stack: AltStack,
}

impl Default for Signals {
    /// 全て既定の動作で、何も止めず、別のスタックは無い。
    fn default() -> Signals {
        Signals { actions: [Action::default(); COUNT], blocked: 0, stack: AltStack::default() }
    }
}

impl Signals {
    /// シグナル `number` の動作を返し、`new` があれば替える。
    ///
    /// # 契約
    /// - 拒む: 1 から 64 の他の番号か、SIGKILL・SIGSTOP の動作を替えようとすれば EINVAL
    /// - 後: 前の動作。覚えるのは、カーネルの知る旗と、SIGKILL・SIGSTOP を除いた止めるシグナル @test(signal_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Option<Action>) -> Result<Action, Errno>)]
    pub fn action(&mut self, number: u32, new: Option<Action>) -> Result<Action, Errno> {
        let index = number.checked_sub(1).ok_or(Errno::Invalid)?;
        let slot = usize::try_from(index).ok().and_then(|index| self.actions.get_mut(index)).ok_or(Errno::Invalid)?;
        let old = *slot;
        if let Some(new) = new {
            if KERNEL_ONLY >> index & 1 != 0 {
                return Err(Errno::Invalid);
            }
            *slot = Action { flags: new.flags & ACTION_FLAGS, mask: new.mask & !KERNEL_ONLY, ..new };
        }
        Ok(old)
    }

    /// 止めているシグナル。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする並び @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 並びはどのビットの組でも
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn blocked(&self) -> u64 {
        self.blocked
    }

    /// 止めているシグナルを `set` で替える。
    ///
    /// # 契約
    /// - 後: 足す・外す・置き換える。SIGKILL と SIGSTOP は止まらない @test(signal_calls_match_linux)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 並びはどのビットの組でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Change, u64))]
    pub const fn block(&mut self, change: Change, set: u64) {
        let set = set & !KERNEL_ONLY;
        self.blocked = match change {
            Change::Block => self.blocked | set,
            Change::Unblock => self.blocked & !set,
            Change::Replace => set,
        };
    }

    /// スタックポインタが `pointer` のときに見える、別のスタックの設定。
    ///
    /// # 契約
    /// - 後: 先頭とバイト数と、使わない・その上で動いている・配るときに外すの旗 @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> AltStack)]
    pub const fn stack(&self, pointer: u32) -> AltStack {
        let state = if self.stack.size == 0 {
            DISABLED
        } else if self.stack.holds(pointer) {
            ON_STACK
        } else {
            0
        };
        AltStack { flags: state | self.stack.flags & AUTO_DISARM, ..self.stack }
    }

    /// スタックポインタが `pointer` のときに、別のスタックを `new` に替える。
    ///
    /// # 契約
    /// - 拒む: 別のスタックの上で動いていれば EPERM、知らない旗なら EINVAL、小さ過ぎれば ENOMEM
    /// - 後: `new` を覚える。使わない旗なら先頭とバイト数は 0 @test(signal_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, AltStack) -> Result<(), Errno>)]
    pub const fn set_stack(&mut self, pointer: u32, new: AltStack) -> Result<(), Errno> {
        if self.stack.holds(pointer) {
            return Err(Errno::NotPermitted);
        }
        let mode = new.flags & !AUTO_DISARM;
        if mode != 0 && mode != ON_STACK && mode != DISABLED {
            return Err(Errno::Invalid);
        }
        if self.stack.start == new.start && self.stack.size == new.size && self.stack.flags == new.flags {
            return Ok(());
        }
        if mode == DISABLED {
            self.stack = AltStack { start: 0, size: 0, flags: new.flags };
            return Ok(());
        }
        if new.size < SMALLEST_STACK {
            return Err(Errno::NoMemory);
        }
        self.stack = new;
        Ok(())
    }

    /// システムコールの送ったシグナル `signal` が何をするか。
    ///
    /// # 契約
    /// - 後: 止めているか無視していれば続け、既定の動作なら終わらせ、他はゲストの関数が処理する @test(writing_without_a_reader_matches_linux)
    #[must_use]
    pub fn sent(&self, signal: Signal) -> Sent {
        let index = number(signal).wrapping_sub(1);
        let handler = self.actions.get(usize::from(index)).map_or(DEFAULT, |action| action.handler);
        if handler == IGNORE || self.blocked >> index & 1 != 0 {
            Sent::Passed
        } else if handler == DEFAULT {
            Sent::Ends
        } else {
            Sent::Handled
        }
    }

    /// 命令の失敗のシグナル `signal` が何をするか。
    ///
    /// # 契約
    /// - 後: 既定の動作なら終わらせる。止めているか無視していても、命令の失敗は先へ進めないので終わらせる。他はゲストの関数が処理する @test(signal_calls_match_linux)
    #[must_use]
    pub fn fate(&self, signal: Signal) -> Fate {
        let index = number(signal).wrapping_sub(1);
        let handler = self.actions.get(usize::from(index)).map_or(DEFAULT, |action| action.handler);
        if handler == DEFAULT || handler == IGNORE || self.blocked >> index & 1 != 0 { Fate::Ends } else { Fate::Handled }
    }
}
