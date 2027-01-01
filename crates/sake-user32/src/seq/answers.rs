//! 段の答えの扱いのうち、列だけで決まるもの。

use sake::end::End;
use kome::ThreadId;
use sake::win::ctx::Ctx;

use super::{Check, Step, state};
use crate::User;
use crate::sent::Sender;

impl Check {
    /// 段の戻り値を待つ送り手 (別のスレッドから送られたメッセージ)。
    ///
    /// # 契約
    /// - 拒む: 送り手の無い、自分の列の段なら `None`
    /// - 後: 答えを待つ送り手か、待たない送り手の印 @test(sake::guests otherwin::the_default_host_matches_windows)
    pub(super) const fn sender(self) -> Option<Sender> {
        match self {
            Check::Reply(sender) => Some(Sender::Waiting(sender)),
            Check::Notify => Some(Sender::Notify),
            Check::Nothing
            | Check::Succeed
            | Check::Answer
            | Check::ListText(..)
            | Check::Erase(_)
            | Check::FramePainted(_)
            | Check::ZeroUnsupported
            | Check::Opens
            | Check::Requested(_)
            | Check::Batched(_)
            | Check::BatchCalc(_)
            | Check::Track(_)
            | Check::DefaultMinMax(_)
            | Check::CalcSize(_)
            | Check::Resize(_)
            | Check::Control { .. }
            | Check::Fill { .. }
            | Check::Equals(_)
            | Check::ParentHandles
            | Check::MenuInit(_)
            | Check::Icon { .. }
            | Check::Colored { .. }
            | Check::Measured(_) => None,
        }
    }
}

/// 一覧が親に問うた知らせの戻り: 親の指した文字を次の段に渡す。
///
/// # 契約
/// - 拒む: 文字を問うたのに受け取る段が次に無ければ `End`
/// - 後: 次の段の答えが親の指した文字の番地 @test(sake::guests listshow::the_default_host_matches_windows)
pub(super) fn listed(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, block: Option<&[u8]>, (image, wanted): (u32, bool)) -> Result<(), End> {
    let text = crate::inherited::listview::received(ctx, block, (image, wanted))?;
    if let Some(Step::List { answer, .. }) = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).and_then(|top| top.steps.front_mut()) {
        *answer = text;
    } else if wanted {
        // 受け取る段が次に無ければ、親の指した文字を黙って捨てずに止まる。
        return Err(state("問うた文字を受け取る段が無い"));
    }
    Ok(())
}
