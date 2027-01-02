//! 鳴っている PlaySound の音: 一つの WAVE の装置と、繰り返すか。

use kome::{Instant, ObjectId, ThreadId};
use sake_save::Save;

use crate::effect::{Effect, Effects};
use crate::wave::clip::Clip;
use crate::wave::deck::{Deck, Media};
use crate::wave::transport::Playing;
use crate::words::Reach;

/// PlaySound の音の流れの装置の番号。MCI の装置の番号は 1 から始まるので重ならない。
const DEVICE: u32 = 0;

/// 鳴っている音。
#[derive(Debug, Save)]
pub struct Chime {
    /// 鳴らす装置。
    deck: Deck,
    /// 鳴り終わったら初めから鳴らし直す。
    looping: bool,
}

impl Chime {
    /// `clip` を今から鳴らす。`ended` は鳴り終わるか止まるときに立てる資源。
    ///
    /// # 契約
    /// - 後: 音の流れを開いて鳴り始め、映像と音のスレッドを起こす @test(a_chime_ends_after_its_length)
    #[must_use]
    pub fn begin(owner: ThreadId, clip: Clip, looping: bool, ended: Option<ObjectId>, now: Instant, effects: &mut Effects) -> Chime {
        let mut deck = Deck::new(owner, String::new(), Some(Media { full: String::new(), clip }));
        let mut chime = Chime { deck, looping };
        chime.restart(now, effects);
        // 鳴らし始める処理は前の再生を終わらせるので、終わりの資源はその後に付ける。始めた所で終わる音はここで立てる。
        chime.deck.ended = ended;
        if !chime.deck.sounding {
            effects.0.extend(ended.map(Effect::Ended));
        }
        chime
    }

    /// 装置を操作する形。
    const fn playing(&mut self) -> Playing<'_> {
        Playing { id: DEVICE, deck: &mut self.deck }
    }

    /// 初めから鳴らす。
    fn restart(&mut self, now: Instant, effects: &mut Effects) {
        // 位置 0 からの全体は装置の範囲の中なので、失敗しない。
        let whole = Reach { from: Some(0), to: None };
        if self.playing().play(whole, None, now, effects).is_err() {
            self.looping = false;
        }
    }

    /// 今まで進める。鳴り終わったら繰り返すか、資源を手放す。
    ///
    /// # 契約
    /// - 後: まだ鳴るなら次に進める時刻と自分、終わったら `None` @test(a_chime_ends_after_its_length)
    #[must_use]
    pub fn advance(mut self, now: Instant, effects: &mut Effects) -> Option<(Chime, Instant)> {
        if let Some(next) = self.playing().advance(now, effects) {
            return Some((self, next));
        }
        if !self.looping || self.deck.media.as_ref().is_some_and(|media| media.clip.len == 0) {
            self.release(effects);
            return None;
        }
        self.restart(now, effects);
        let next = self.playing().advance(now, effects)?;
        Some((self, next))
    }

    /// 止めて資源を手放す。
    ///
    /// # 契約
    /// - 後: 音の流れを閉じ、待っているスレッドを起こしてから資源を手放す @test(a_chime_ends_after_its_length)
    pub fn stop(mut self, now: Instant, effects: &mut Effects) {
        self.playing().close(now, effects);
        self.release(effects);
    }

    /// 再生の終わりを待つ資源を手放す。
    fn release(self, effects: &mut Effects) {
        effects.0.extend(self.deck.ended.map(Effect::Release));
    }
}

#[cfg(test)]
mod tests;
