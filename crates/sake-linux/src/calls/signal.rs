//! シグナルの設定のシステムコール。

use sake::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::Service;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::signals::{Action, AltStack, Change};

/// カーネルのシグナルの並びの長さ (sigset_t)。
const SET: u32 = 8;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ゲストの `at` の並びを読む。`at` が 0 なら無い。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` が 0 なら `None`、他は `N` バイト @test(signal_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<[u8; N]>, Failure>)]
    pub(super) fn given<const N: usize>(&mut self, at: u32) -> Result<Option<[u8; N]>, Failure> {
        if at == 0 {
            return Ok(None);
        }
        let mut bytes = [0; N];
        if self.memory.copy_in(at, &mut bytes)? < N { Err(Errno::BadAddress.into()) } else { Ok(Some(bytes)) }
    }

    /// 前の設定の並び `bytes` をゲストの `at` へ書く。`at` が 0 なら書かない。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` に `bytes` があり、答えは 0 @test(signal_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<u32, Failure>)]
    pub(super) fn give(&mut self, at: u32, bytes: &[u8]) -> Result<u32, Failure> {
        if at != 0 && self.memory.copy_out(at, bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// rt_sigaction(2)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でないか、番号が正しくなければ EINVAL、触れられない番地なら EFAULT
    /// - 後: `new` があれば動作を替え、`old` があれば前の動作を書く @test(signal_calls_match_linux)
    /// - 変える: self.memory, self.signals
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の動作を書けない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn signal_action(&mut self, number: u32, new: u32, old: u32, len: u32) -> Result<u32, Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let new = self.given(new)?;
        let before = self.signals.action(number, new.as_ref().map(Action::read))?;
        self.give(old, &before.bytes())
    }

    /// rt_sigprocmask(2)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でないか、替え方の番号が正しくなければ EINVAL、触れられない番地なら EFAULT
    /// - 後: `new` があれば止めるシグナルを替え、`old` があれば前の並びを書く @test(signal_calls_match_linux)
    /// - 変える: self.memory, self.signals
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の並びを書けない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn signal_mask(&mut self, how: u32, new: u32, old: u32, len: u32) -> Result<u32, Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let before = self.signals.blocked();
        if let Some(new) = self.given(new)? {
            self.signals.block(Change::numbered(how)?, u64::from_le_bytes(new));
        }
        self.give(old, &before.to_le_bytes())
    }

    /// sigaltstack(2)。`pointer` は呼んだスレッドのスタックポインタ。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、[`crate::signals::Signals::set_stack`] が断ればその理由
    /// - 後: `new` があれば別のスタックを替え、`old` があれば前の設定を書く @test(signal_calls_match_linux)
    /// - 変える: self.memory, self.signals
    /// - 失敗: 変えうる self.memory, self.signals — 替えた後で、前の設定を書けない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn signal_stack(&mut self, pointer: u32, new: u32, old: u32) -> Result<u32, Failure> {
        let new = self.given(new)?;
        let before = self.signals.stack(pointer);
        if let Some(new) = new {
            self.signals.set_stack(pointer, AltStack::read(&new))?;
        }
        self.give(old, &before.bytes())
    }
}
