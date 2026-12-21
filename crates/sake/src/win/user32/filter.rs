//! メッセージの濾過: ChangeWindowMessageFilter。
//!
//! 整合性の低いプロセスから受け取ってよいメッセージの、プロセスごとの表を変える。sake のプロセスはどれも同じ整合性なので、
//! 表はメッセージの届き方を変えない。答えと最後のエラーは表で決まる (Windows 実機 guest/msgfilter.golden、808): 足す
//! (MSGFLT_ADD) は何度でも TRUE、除く (MSGFLT_REMOVE) は足してある間だけ TRUE で、除いた後の二度目は FALSE と
//! ERROR_INVALID_PARAMETER。0x10000 以上のメッセージと 0・3 の指定は FALSE と ERROR_INVALID_PARAMETER。TRUE の時は最後の
//! エラーを変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::Reply;

/// メッセージの濾過の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "ChangeWindowMessageFilter", change_window_message_filter),
];

/// MSGFLT_ADD。
const ADD: u32 = 1;
/// MSGFLT_REMOVE。
const REMOVE: u32 = 2;

/// 表の一つのメッセージの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// 足してある。
    Added,
    /// 足した後で除いた。
    Removed,
}

/// プロセスの濾過の表 (メッセージの番号の順)。
#[derive(Debug, Default)]
pub struct MessageFilter {
    entries: Vec<(u16, Entry)>,
}

impl MessageFilter {
    /// `message` の状態。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 表に載っていればその状態、無ければ `None`
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&MessageFilter, u16) -> Option<Entry>)]
    fn entry(&self, message: u16) -> Option<Entry> {
        self.entries.binary_search_by_key(&message, |&(key, _)| key).ok().and_then(|at| self.entries.get(at)).map(|&(_, entry)| entry)
    }

    /// `message` の状態を `entry` にする。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `message` の状態が `entry` (表は番号の順のまま)
    /// - 変える: self.entries
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と状態はどの値でも (表に書くだけ)
    #[flux_rs::spec(fn(&mut MessageFilter, u16, Entry))]
    fn set(&mut self, message: u16, entry: Entry) {
        match self.entries.binary_search_by_key(&message, |&(key, _)| key) {
            Ok(at) => {
                if let Some(slot) = self.entries.get_mut(at) {
                    slot.1 = entry;
                }
            }
            Err(at) => self.entries.insert(at, (message, entry)),
        }
    }
}

/// ChangeWindowMessageFilter の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// TRUE で、メッセージの状態をこれにする。
    Becomes(u16, Entry),
    /// FALSE と ERROR_INVALID_PARAMETER (表は変えない)。
    Invalid,
}

/// `message` を指定 `flag` で、今の状態 `entry` から変える答え。
///
/// # 契約
/// - 拒む: 3 を超える指定、0x10000 以上のメッセージの足す以外の指定、足していない (表に無い) メッセージを除くなら、その場合
/// - 後: 0x10000 以上のメッセージを足すのと 0・3 の指定は [`Outcome::Invalid`]。足すは [`Entry::Added`] になる。除くは足して
///   あれば [`Entry::Removed`] になり、除いた後なら [`Outcome::Invalid`] (guest/msgfilter.golden) @kani(user_message_filter_outcome) @test(sake::guests msgfilter::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, Option<Entry>) -> Result<Outcome, User32Case>)]
pub fn outcome(message: u32, flag: u32, entry: Option<Entry>) -> Result<Outcome, User32Case> {
    if flag > 3 {
        return Err(User32Case::MessageFilterFlagUnmeasured);
    }
    // 表に載るのは 16 ビットのメッセージだけ (0x10000 以上を足すのは ERROR_INVALID_PARAMETER)。
    let Ok(narrow) = u16::try_from(message) else {
        return if flag == ADD { Ok(Outcome::Invalid) } else { Err(User32Case::MessageFilterWideNotAdd) };
    };
    match (flag, entry) {
        (ADD, _) => Ok(Outcome::Becomes(narrow, Entry::Added)),
        (REMOVE, Some(Entry::Added)) => Ok(Outcome::Becomes(narrow, Entry::Removed)),
        (REMOVE, None) => Err(User32Case::MessageFilterNeverAdded),
        // 除いた後にもう一度除くのと、指定 0・3 (4 以上は上で断った)。
        _ => Ok(Outcome::Invalid),
    }
}

/// # 契約
/// - 拒む: [`outcome`] が断る組なら `Unsupported`
/// - 後: [`outcome`] の答え。TRUE なら表を変えて最後のエラーを変えない。FALSE なら ERROR_INVALID_PARAMETER @test(sake::guests msgfilter::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn change_window_message_filter(ctx: &mut Ctx<'_, '_, User>, (message, flag): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ChangeWindowMessageFilter";
    let entry = u16::try_from(message).ok().and_then(|narrow| ctx.core().message_filter.entry(narrow));
    match outcome(message, flag, entry).map_err(|case| unsupported(API, case))? {
        Outcome::Becomes(narrow, entry) => {
            ctx.parts().1.message_filter.set(narrow, entry);
            Ok(Reply::Return(TRUE))
        }
        Outcome::Invalid => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    }
}
