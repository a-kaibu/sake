//! シグナルの設定のシステムコール。

mod descriptor;
mod wait;

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::{Request, Service, SignalCall};
use crate::errno::Errno;
use crate::input::Input;
use crate::end::{Case, state};
use crate::mman::{Failure, Waits};
use crate::signals::{Action, AltStack, Change, Record, Standing};

/// カーネルのシグナルの並びの長さ (sigset_t)。
pub(super) const SET: u64 = 8;

/// 別のスタックの大きさの下限 (MINSIGSTKSZ)。
///
/// # 契約
/// - 後: i386 は 2048、Arm64 は 5120 @test(signal_calls_match_linux)
#[flux_rs::spec(fn(Abi) -> u64{v: v >= 2048})]
pub(crate) const fn smallest_stack(abi: Abi) -> u64 {
    match abi {
        Abi::I386 | Abi::X64 => 2048,
        Abi::Arm64 => 5120,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ゲストの `at` の並びを読む。`at` が 0 なら無い。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` が 0 なら `None`、他は `len` バイト @test(signal_calls_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u64, usize) -> Result<Option<Vec<u8>>, Failure>)]
    pub(super) fn given(&mut self, at: u64, len: usize) -> Result<Option<Vec<u8>>, Failure> {
        if at == 0 {
            return Ok(None);
        }
        let mut bytes = vec![0; len];
        if self.memory.copy_in(at, &mut bytes)? < len { Err(Errno::BadAddress.into()) } else { Ok(Some(bytes)) }
    }

    /// ゲストの `at` の `len` バイト。`at` が 0 でも読もうとする。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `len` バイト @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u64, usize) -> Result<Vec<u8>, Failure>)]
    pub(super) fn read_all(&mut self, at: u64, len: usize) -> Result<Vec<u8>, Failure> {
        let mut bytes = vec![0; len];
        if self.memory.copy_in(at, &mut bytes)? < len { Err(Errno::BadAddress.into()) } else { Ok(bytes) }
    }

    /// `bytes` をゲストの `at` へ書く。`at` が 0 でも書こうとする。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` に `bytes` がある @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<(), Failure>)]
    pub(super) fn write_all(&mut self, at: u64, bytes: &[u8]) -> Result<(), Failure> {
        if self.memory.copy_out(at, bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(()) }
    }

    /// 前の設定の並び `bytes` をゲストの `at` へ書く。`at` が 0 なら書かない。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` に `bytes` があり、答えは 0 @test(signal_calls_match_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<u64, Failure>)]
    pub(super) fn give(&mut self, at: u64, bytes: &[u8]) -> Result<u64, Failure> {
        if at != 0 && self.memory.copy_out(at, bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// rt_sigaction(2)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でないか、番号が正しくなければ EINVAL、触れられない番地なら EFAULT
    /// - 後: `new` があれば動作を替え、`old` があれば前の動作を書く @test(signal_calls_match_linux)
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の動作を書けない
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn signal_action(&mut self, number: u32, new: u64, old: u64, len: u64) -> Result<u64, Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let new = self.given(new, Action::record(self.abi))?.and_then(|bytes| Action::read(self.abi, &bytes));
        let replaced = self.process.handlers.action(number, new)?;
        if let Some(signal) = replaced.ignored {
            self.signals.discard(&mut self.process.handlers, signal);
        }
        let before = replaced.old;
        self.give(old, &before.bytes(self.abi))
    }

    /// rt_sigprocmask(2)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でないか、替え方の番号が正しくなければ EINVAL、触れられない番地なら EFAULT
    /// - 後: `new` があれば止めるシグナルを替え、`old` があれば前の並びを書く @test(signal_calls_match_linux)
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の並びを書けない
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn signal_mask(&mut self, how: u32, new: u64, old: u64, len: u64) -> Result<u64, Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let before = self.signals.blocked();
        if let Some(new) = self.given(new, 8)?.and_then(|bytes| bytes.as_array().copied()) {
            self.signals.block(Change::numbered(how)?, u64::from_le_bytes(new));
        }
        self.give(old, &before.to_le_bytes())
    }

    /// sigaltstack(2)。`pointer` は呼んだスレッドのスタックポインタ。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、[`crate::signals::Signals::set_stack`] が断ればその理由
    /// - 後: `new` があれば別のスタックを替え、`old` があれば前の設定を書く @test(signal_calls_match_linux)
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の設定を書けない
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn signal_stack(&mut self, pointer: u64, new: u64, old: u64) -> Result<u64, Failure> {
        let new = self.given(new, AltStack::record(self.abi))?.and_then(|bytes| AltStack::read(self.abi, &bytes));
        let before = self.signals.stack(pointer);
        if let Some(new) = new {
            self.signals.set_stack(new, Standing { pointer, smallest: smallest_stack(self.abi) })?;
        }
        self.give(old, &before.bytes(self.abi))
    }

    /// rt_sigsuspend(2)。止めるシグナルを `set` の並びにして、ゲストの関数が受けるシグナルが届くまで待つ。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でなければ EINVAL、触れられない番地なら EFAULT
    /// - 後: 待つ。届いたシグナルが中断し、関数から戻ると前の並びになる @test(handlers_run_like_linux)
    pub(super) fn signal_suspend(&mut self, set: u64, len: u64) -> Result<u64, Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let set = self.given(set, 8)?.and_then(|bytes| bytes.as_array().copied()).ok_or(Errno::BadAddress)?;
        Err(self.suspend_until_signal(u64::from_le_bytes(set)))
    }

    /// sigsuspend(2) と pause(2): 止めるシグナルを `set` にして、シグナルを待つ。
    pub(super) const fn suspend_until_signal(&mut self, set: u64) -> Failure {
        self.signals.suspend(set);
        Failure::Waits(Waits { case: Case::EndlessSignal, done: 0, until: None, input: false, opened: None, queued: 0, reading: None })
    }

    /// rt_sigpending(2)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 を超えれば EINVAL、触れられない番地なら EFAULT
    /// - 後: `at` に、届いて止めているシグナルの並びの前の `len` バイト @test(handlers_run_like_linux)
    pub(super) fn signal_pending(&mut self, at: u64, len: u64) -> Result<u64, Failure> {
        let Some(len) = usize::try_from(len).ok().filter(|len| *len <= 8) else { return Err(Errno::Invalid.into()) };
        let set = self.signals.pending(&self.process.handlers).to_le_bytes();
        let part = set.get(..len).ok_or_else(|| state("シグナルの集まりの長さ"))?;
        if self.memory.copy_out(at, part)? < part.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// シグナルの呼び出し `wanted` を行う。
    pub(super) fn signal_call(&mut self, wanted: SignalCall, request: &Request) -> Result<u64, Failure> {
        let [first, second, third, fourth, ..] = request.arguments;
        match wanted {
            SignalCall::Action => self.signal_action(low32(first), second, third, fourth),
            SignalCall::Mask => self.signal_mask(low32(first), second, third, fourth),
            SignalCall::Stack => self.signal_stack(request.pointer, first, second),
            SignalCall::Suspend => self.signal_suspend(first, second),
            SignalCall::OldSuspend => Err(self.suspend_until_signal(u64::from(low32(third)))),
            SignalCall::Pause => Err(self.suspend_until_signal(self.signals.blocked())),
            SignalCall::Wait(shape) => self.signal_wait((first, fourth), second, (third, shape)),
            SignalCall::Pending => self.signal_pending(first, second),
        }
    }
}
