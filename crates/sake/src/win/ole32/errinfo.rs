//! スレッドのエラーの情報の覚えと、情報の関数を呼んだ続きの形。関数は `sake-ole32` の `errinfo`。

use kome::{ProcessId, ThreadId};
use sake_ordered::BTreeMap;
use sake_save::Save;
use crate::end::End;
use crate::guest::Va;
use crate::win::Env;
use crate::win::abi::{self, Guest};
use crate::win::cases::Ole32Case;
use super::object::Method;

#[cfg(kani)]
mod proofs;

/// 一つのスレッドの情報。情報に触れたスレッドだけが持つ。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
pub struct Slot {
    /// 持っている情報 (IErrorInfo を出すオブジェクト)。0 は無し。
    #[save(1)]
    pub held: u32,
}

impl Slot {
    /// 持つ情報を `new` にする。
    ///
    /// # 契約
    /// - 後: `new` を持ち、前に持っていた情報を返す @kani(ole_error_slot)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> u32)]
    pub const fn replace(&mut self, new: u32) -> u32 {
        core::mem::replace(&mut self.held, new)
    }

    /// 渡し終えた情報 `given` を手放す。
    ///
    /// # 契約
    /// - 後: `given` をまだ持っていれば手放す。渡す間に入れ替わっていれば、新しい情報のまま @kani(ole_error_slot)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub const fn give(&mut self, given: u32) -> bool {
        let whole = self.held == given;
        if whole {
            self.held = 0;
        }
        whole
    }
}

/// スレッドごとの情報。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Errors(pub BTreeMap<ThreadId, Slot>);

impl Errors {
    /// スレッド `thread` の欄を作る (初めての CoInitialize・SetErrorInfo・GetErrorInfo)。
    ///
    /// # 契約
    /// - 後: 欄がある。初めてなら真 @test(sake::guests errtouch::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> bool)]
    pub fn touch(&mut self, thread: ThreadId) -> bool {
        let first = !self.0.contains_key(&thread);
        self.0.entry(thread).or_default();
        first
    }

    /// スレッド `thread` の情報を手放す (最後の CoUninitialize)。
    ///
    /// # 契約
    /// - 拒む: 情報を持っていなければ `None`
    /// - 後: 持っていた情報。触れたことは覚えたまま @test(sake::guests errgive::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub fn abandon(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.get_mut(&thread).map(|slot| slot.replace(0)).filter(|held| *held != 0)
    }

    /// 終わるスレッド `thread` の覚えを消す。
    ///
    /// # 契約
    /// - 拒む: 情報を持っていなければ `None`
    /// - 後: 持っていた情報。スレッドの覚えは無い @test(sake::guests errgive::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub fn thread_ends(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.remove(&thread).map(|slot| slot.held).filter(|held| *held != 0)
    }
}

/// オブジェクトの関数が戻った後の続き。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Step {
    /// 前の情報を Release した。新しい情報を AddRef する。
    #[save(1)]
    Released {
        /// 新しい情報 (0 は無し)。
        #[save(1)]
        new: u32,
    },
    /// 情報に QueryInterface を頼んだ。
    #[save(2)]
    Asked {
        /// 頼んだ情報。
        #[save(1)]
        object: u32,
        /// GetErrorInfo の出力先。
        #[save(2)]
        out: u32,
    },
}

/// 終わるスレッドが手放す情報 `object` の Release の番地。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ `SetErrorInfo` の `UnreadableHeldInfo`、kome の失敗なら `End`
/// - 後: 関数の表の Release の語 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<u32, End>)]
pub(in crate::win) fn releaser(process: ProcessId, env: &mut Env<'_>, object: u32) -> Result<u32, End> {
    const API: &str = "SetErrorInfo";
    let table = abi::read_value::<u32>(process, env, Va::new(object)).or_unsupported(API, Ole32Case::UnreadableHeldInfo)?;
    abi::read_value::<u32>(process, env, Va::new(table.wrapping_add(Method::Release.offset()))).or_unsupported(API, Ole32Case::UnreadableHeldInfo)
}
