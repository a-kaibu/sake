//! 段の答えの扱いのうち、列だけで決まるもの。

use super::Check;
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
