//! スレッドのエラーの情報 (`SetErrorInfo`・`GetErrorInfo`)。Windows と同じく COM の側が持ち、oleaut32 と ole32 の両方が輸出する。
//!
//! 全て Windows 実機 (guest/errinfo.golden・guest/errgive.golden) で測った。情報はスレッドごとに一つ持つ。
//! - SetErrorInfo は、持っていた情報を Release してから、新しい情報を AddRef する。
//! - GetErrorInfo は、情報に IErrorInfo を QueryInterface で頼む。断られれば NULL を書いてその答えを返し、情報は持ったまま。受け取れば情報を
//!   Release して手放す。情報が無ければ NULL を書いて S_FALSE。
//! - 予約の引数が 0 でなければ E_INVALIDARG (GetErrorInfo は NULL を書く)。
//! - スレッドで初めて情報に触れた呼び出しは、最後のエラーを 0 にする。CoInitialize・OleInitialize を先に呼んでいれば変えない (guest/errtouch.golden)。
//! - 最後の CoUninitialize と、COM を初期化したまま終わるスレッドは、情報を Release して手放す。COM を初期化していないスレッドは、情報を
//!   Release しないまま終わる。

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::word::Word;

pub mod calls;
#[cfg(kani)]
mod proofs;

/// 関数の表の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 表の番地。
    pub table: u32,
    /// 欄の番号。
    pub slot: u32,
}

impl Entry {
    /// 欄の番地。欄は番地の幅。
    ///
    /// # 契約
    /// - 後: 表から番号の語ぶん後ろ (4 GB で折り返す) @test(an_entry_is_one_word_per_slot)
    #[must_use]
    pub const fn at(self, word: Word) -> u32 {
        self.table.wrapping_add(self.slot.wrapping_mul(word.size()))
    }
}

/// 一つのスレッドの情報。情報に触れたスレッドだけが持つ。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
pub struct Slot {
    /// 持っている情報 (IErrorInfo を出すオブジェクト)。0 は無し。
    pub held: u32,
}

impl Slot {
    /// 持つ情報を `new` にする。
    ///
    /// # 契約
    /// - 後: `new` を持ち、前に持っていた情報を返す @kani(ole_error_slot)
    #[flux_rs::spec(fn(&mut Self, u32) -> u32)]
    pub const fn replace(&mut self, new: u32) -> u32 {
        core::mem::replace(&mut self.held, new)
    }

    /// 渡し終えた情報 `given` を手放す。
    ///
    /// # 契約
    /// - 後: `given` をまだ持っていれば手放す。渡す間に入れ替わっていれば、新しい情報のまま @kani(ole_error_slot)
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
pub struct Errors(pub BTreeMap<ThreadId, Slot>);

impl Errors {
    /// スレッド `thread` の欄を作る (初めての CoInitialize・SetErrorInfo・GetErrorInfo)。
    ///
    /// # 契約
    /// - 後: 欄がある。初めてなら真 @test(sake::guests errtouch::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub fn abandon(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.get_mut(&thread).map(|slot| slot.replace(0)).filter(|held| *held != 0)
    }

    /// 終わるスレッド `thread` の覚えを消す。
    ///
    /// # 契約
    /// - 拒む: 情報を持っていなければ `None`
    /// - 後: 持っていた情報。スレッドの覚えは無い @test(sake::guests errgive::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub fn thread_ends(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.remove(&thread).map(|slot| slot.held).filter(|held| *held != 0)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_winapi::word::Word;

    use super::Entry;

    proptest! {
        /// 欄は番地の幅ずつ並ぶ。
        #[test]
        fn an_entry_is_one_word_per_slot(table in any::<u32>(), slot in 0_u32..64, wide in any::<bool>()) {
            let word = if wide { Word::Wide } else { Word::Narrow };
            let size = if wide { 8 } else { 4 };
            prop_assert_eq!(Entry { table, slot }.at(word), table.wrapping_add(slot.wrapping_mul(size)));
        }
    }
}
