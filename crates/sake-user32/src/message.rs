//! 一つのメッセージ (MSG) の形と時刻と、取り出すメッセージの選び方。

use sake_save::Save;
use super::Hwnd;
use crate::User;
use crate::seq::Words;
use sake::end::{End, Unsupported};
use sake::win::portable::MsgAt;
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::win::{Reply, access_violation, state};
pub use sake_user32_core::message::{Msg as Message, TickCount};
use sake_user32_core::changes::MessageRange;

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
    let mut bytes = vec![0u8; Message::len(msg.width())];
    Ok(match abi::read_into(ctx.core().process, ctx.env(), msg.at(), &mut bytes).or_fault()? {
        Ok(()) => Ok(Message::from_bytes(msg.width(), &bytes).ok_or(state("MSG の長さが違う"))?),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の hwnd・first・last)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filter {
    /// 宛先。
    #[save(1)]
    pub target: Target,
    /// 番号の範囲。上限 0 は上限なし、逆順は両端を含む区間の外側。`None` なら全て。
    #[save(2)]
    pub range: Option<(u32, u32)>,
}

/// 取り出すメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Target {
    /// 全て (hwnd が NULL)。
    #[save(1)]
    Any,
    /// スレッドへのメッセージだけ (hwnd が -1)。
    #[save(2)]
    Thread,
    /// このウィンドウへのメッセージだけ。
    #[save(3)]
    Window(#[save(1)] Hwnd),
}

impl Filter {
    /// `first`・`last` から作る。両方 0 なら全ての番号。
    ///
    /// # 契約
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @test(exhaustive_message_ranges)
    #[must_use]
    pub const fn new(target: Target, range: MessageRange) -> Filter {
        let MessageRange { first, last } = range;
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
    #[must_use]
    pub const fn accepts(&self, hwnd: Hwnd, message: u32) -> bool {
        let target = match self.target {
            Target::Any => true,
            Target::Thread => hwnd.0 == 0,
            Target::Window(window) => window.0 == hwnd.0,
        };
        let range = match self.range {
            None => true,
            Some((first, last)) => MessageRange { first, last }.holds(message),
        };
        target && range
    }
}
