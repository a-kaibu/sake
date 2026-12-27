//! メッセージの濾過: ChangeWindowMessageFilter。
//!
//! 整合性の低いプロセスから受け取ってよいメッセージの、プロセスごとの表を変える。sake のプロセスはどれも同じ整合性なので、
//! 表はメッセージの届き方を変えない。答えと最後のエラーは表で決まる (Windows 実機 guest/msgfilter.golden、808): 足す
//! (MSGFLT_ADD) は何度でも TRUE、除く (MSGFLT_REMOVE) は足してある間だけ TRUE で、除いた後の二度目は FALSE と
//! ERROR_INVALID_PARAMETER。0x10000 以上のメッセージと 0・3 の指定は FALSE と ERROR_INVALID_PARAMETER。TRUE の時は最後の
//! エラーを変えない。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Flags, Hwnd, MessageNumber};
use sake_user32_core::ask::filter::{View, change_window_message_filter_ex};
use sake::win::step::Guest;
use crate::desktop::DESKTOP;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::Reply;

/// メッセージの濾過の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "ChangeWindowMessageFilter", change_window_message_filter),
    row!(User32, "ChangeWindowMessageFilterEx", pure(filtering) change_window_message_filter_ex),
];

fn filtering<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    View { windows: &user.windows, thread, desktop: Hwnd(DESKTOP), filter: &mut user.local.message_filter, guest: Guest::new(env, process) }
}

/// メッセージの濾過の表は [`sake_user32_core::ask::filter`] にある。
pub use sake_user32_core::ask::filter::{Entry, MessageFilter};

/// MSGFLT_ADD。
const ADD: u32 = 1;
/// MSGFLT_REMOVE。
const REMOVE: u32 = 2;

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
pub fn outcome(MessageNumber(message): MessageNumber, Flags(flag): Flags, entry: Option<Entry>) -> Result<Outcome, User32Case> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, (MessageNumber, Flags)) -> Result<Reply, End>)]
fn change_window_message_filter(ctx: &mut Ctx<'_, '_, User>, (message, flag): (MessageNumber, Flags)) -> Result<Reply, End> {
    const API: &str = "ChangeWindowMessageFilter";
    let entry = ctx.dll().local.message_filter.entry(message);
    match outcome(message, flag, entry).map_err(|case| unsupported(API, case))? {
        Outcome::Becomes(narrow, entry) => {
            ctx.dll_mut().local.message_filter.set(narrow, entry);
            Ok(Reply::Return(TRUE))
        }
        Outcome::Invalid => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    }
}
