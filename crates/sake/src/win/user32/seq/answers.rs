//! 段の答えの扱いのうち、列だけで決まるもの。

use super::{Check, Send, Sequence, Step};
use crate::win::user32::sent::Sender;

impl Check {
    /// 段の戻り値を待つ送り手 (別のスレッドから送られたメッセージ)。
    ///
    /// # 契約
    /// - 拒む: 送り手の無い、自分の列の段なら `None`
    /// - 後: 答えを待つ送り手か、待たない送り手の印 @test(sake::guests otherwin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Self) -> Option<Sender>)]
    pub(super) const fn sender(self) -> Option<Sender> {
        match self {
            Check::Reply(sender) => Some(Sender::Waiting(sender)),
            Check::Notify => Some(Sender::Notify),
            Check::Nothing
            | Check::Succeed
            | Check::Answer
            | Check::Erase(_)
            | Check::FramePainted(_)
            | Check::ZeroUnsupported(_)
            | Check::Requested(_)
            | Check::Track(_)
            | Check::CalcSize(_)
            | Check::Resize(_)
            | Check::Control { .. }
            | Check::Fill { .. }
            | Check::Equals(_)
            | Check::MenuInit(_)
            | Check::IconFound
            | Check::SamePlace { .. } => None,
        }
    }
}

impl Sequence {
    /// 列の先頭に続く、メッセージ `skipped` を送る段を全て捨てる。
    ///
    /// # 契約
    /// - 後: 先頭が `skipped` を送る段でない。他の段と並びは変えない @test(sake::guests bgiwin::the_default_host_matches_windows)
    /// - 変える: self.steps
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(super) fn skip(&mut self, skipped: u32) {
        while matches!(self.steps.front(), Some(Step::Send(Send { message, .. })) if *message == skipped) {
            self.steps.pop_front();
        }
    }
}
