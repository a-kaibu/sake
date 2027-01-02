//! 一つのメッセージ (MSG) の形と時刻と、取り出すメッセージの選び方。

use crate::User;
use crate::seq::Words;
use sake::end::{End, Unsupported};
use sake::win::portable::MsgAt;
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::win::{Reply, access_violation, state};
pub use sake_user32_core::message::{Msg as Message, TickCount};
pub use sake_user32_core::msgfilter::{Filter, Target};

/// 32 ビットの手続きに渡すメッセージの番号と引数。引数が 32 ビットに収まらなければ、関数 `api` を名前を付けて止める。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない引数は `End` @test(sake-user32-core::message::tests narrowed_words_keep_their_values)
pub(crate) fn words(api: &'static str, posted: Message) -> Result<Words, End> {
    let word = |value| sake_user32_core::message::narrow(value).map_err(|lost| End::Unsupported(Unsupported::Wide { api, lost }));
    Ok(Words { message: posted.message, wparam: word(posted.wparam)?, lparam: word(posted.lparam)? })
}

/// ゲストの `msg` の MSG を読む。読めなければ、呼び出しの例外の答え。
#[flux_rs::spec(fn(&mut Ctx<User>, MsgAt) -> Result<Result<Message, Reply>, End>)]
pub(crate) fn read_msg(ctx: &mut Ctx<'_, '_, User>, msg: MsgAt) -> Result<Result<Message, Reply>, End> {
    let at = ctx.at();
    let mut bytes = sake_winapi::guest::Short::from_elem(0u8, Message::len(msg.width()));
    Ok(match abi::read_into(ctx.core().process, ctx.env(), msg.at(), &mut bytes).or_fault()? {
        Ok(()) => Ok(Message::from_bytes(msg.width(), &bytes).ok_or(state("MSG の長さが違う"))?),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}
