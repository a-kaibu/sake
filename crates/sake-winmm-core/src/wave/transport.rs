//! 開いた WAVE の装置の再生・停止・移動。装置を書き換え、呼び手がすることを順に返す ([`Effects`])。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。待っている知らせは、鳴らし直す・止める・閉じるときに中断として届く。

use kome::{Instant, ObjectId};
use sake_host::{Sound, SoundFormat, SoundSample, SoundStream};
use sake_winapi::args::Hwnd;

use super::deck::Deck;
use super::pcm::{Pcm, Sample};
use super::play::{Resumed, Travel};
use crate::code::Code;
use crate::layout::mci_stream;
use crate::mci::Notice;
use crate::words::{Goal, Reach};

#[cfg(test)]
mod tests;

/// 装置の操作の後に呼び手がすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// ホストへ音の知らせを渡す。
    Sound(Sound),
    /// 再生の終わりを待つスレッドの印を立てる。
    Ended(ObjectId),
    /// ウィンドウへ MM_MCINOTIFY を届ける。
    Notify {
        /// 知らせを求めたウィンドウ。
        target: Hwnd,
        /// 理由。
        notice: Notice,
        /// 装置の番号。
        id: u32,
    },
    /// 映像と音のスレッドを起こす。
    Wake,
}

/// [`Effect`] の並び。書いた順にする。
#[derive(Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Effects(pub Vec<Effect>);

/// 番号 `id` の装置の音の流れ (動画の装置と番号を分け合うので重ならない)。
///
/// # 契約
/// - 後: [`mci_stream`] の番号の流れ @test(prop_a_played_deck_is_closed_and_tells_once)
#[must_use]
pub const fn stream(id: u32) -> SoundStream {
    SoundStream(mci_stream(id))
}

/// ホストへ渡す形式。
///
/// # 契約
/// - 後: 周波数・チャンネル数と、ビット数の表し方 @test(prop_a_played_deck_is_closed_and_tells_once) @test(sake::gui gui::the_gui_scenario_matches_windows)
#[must_use]
pub const fn sound(pcm: Pcm) -> SoundFormat {
    let sample = match pcm.sample() {
        Sample::Unsigned8 => SoundSample::Unsigned8,
        Sample::Signed16 => SoundSample::Signed16,
        Sample::Float32 => SoundSample::Float32,
    };
    SoundFormat { rate: pcm.rate(), channels: pcm.channels(), sample }
}

/// 番号 `id` の開いた装置と、その番号。
#[derive(Debug)]
pub struct Playing<'a> {
    /// 装置の番号。
    pub id: u32,
    /// 装置。
    pub deck: &'a mut Deck,
}

impl Playing<'_> {
    /// 今の位置。
    ///
    /// # 契約
    /// - 後: 位置のバイト (ファイルの無い装置は 0) @test(prop_positions_stay_in_the_file)
    #[must_use]
    pub fn position(&self, now: Instant) -> u32 {
        match &self.deck.media {
            Some(media) => self.deck.player().position(media.clip.pcm, now),
            None => 0,
        }
    }

    /// 開いている音の流れを閉じる。
    ///
    /// # 契約
    /// - 後: 音の流れを開いていない。開いていたなら閉じる知らせを一つ出す @test(prop_a_played_deck_is_closed_and_tells_once)
    pub fn silence(&mut self, effects: &mut Effects) {
        if std::mem::take(&mut self.deck.sounding) {
            effects.0.push(Effect::Sound(Sound::Close { stream: stream(self.id) }));
        }
    }

    /// 今まで進める: 鳴った音をホストへ渡し、終わりなら止めて知らせる。
    ///
    /// # 契約
    /// - 後: 鳴っていれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(prop_a_played_deck_is_closed_and_tells_once)
    pub fn advance(&mut self, now: Instant, effects: &mut Effects) -> Option<Instant> {
        let step = self.deck.advance(now)?;
        let target = if step.next.is_none() { self.deck.notify.take() } else { None };
        if !step.bytes.is_empty() {
            effects.0.push(Effect::Sound(Sound::Play { stream: stream(self.id), at: now, bytes: step.bytes }));
        }
        if step.next.is_some() {
            return step.next;
        }
        self.silence(effects);
        effects.0.extend(self.deck.ended.map(Effect::Ended));
        effects.0.extend(target.map(|target| Effect::Notify { target, notice: Notice::Finished, id: self.id }));
        None
    }

    /// 今の再生を `at` で終わらせる: 待っている知らせを中断として届け、終わりを待つスレッドを起こす。
    ///
    /// # 契約
    /// - 後: 装置は `at` で止まり、音の流れも待っている知らせも無い @test(prop_a_played_deck_is_closed_and_tells_once)
    pub fn halt(&mut self, at: u32, effects: &mut Effects) {
        let mut player = self.deck.player();
        player.halt(at);
        self.deck.keep(player);
        let waiting = self.deck.notify.take();
        self.silence(effects);
        effects.0.extend(self.deck.ended.map(Effect::Ended));
        effects.0.extend(waiting.map(|target| Effect::Notify { target, notice: Notice::Aborted, id: self.id }));
    }

    /// `reach` の範囲を鳴らす。終わりに `notify` へ知らせる。
    ///
    /// # Errors
    ///
    /// 範囲の誤りは [`Deck::range`] の答え。
    ///
    /// # 契約
    /// - 後: 前の再生を中断し、範囲の始まりから進み、流れを開く。続きがあれば映像と音のスレッドを起こす @test(prop_a_played_deck_is_closed_and_tells_once)
    pub fn play(&mut self, reach: Reach, notify: Option<Hwnd>, now: Instant, effects: &mut Effects) -> Result<(), Code> {
        self.advance(now, effects);
        let segment = self.deck.range(reach, now)?;
        let Some(pcm) = self.deck.media.as_ref().map(|media| media.clip.pcm) else { return Err(Code::UnsupportedFunction) };
        self.halt(segment.from, effects);
        let mut player = self.deck.player();
        player.start(segment, now);
        self.deck.keep(player);
        self.deck.notify = notify;
        self.deck.sounding = true;
        effects.0.push(Effect::Sound(Sound::Open { stream: stream(self.id), format: sound(pcm) }));
        if self.advance(now, effects).is_some() {
            effects.0.push(Effect::Wake);
        }
        Ok(())
    }

    /// 今の所で止める。
    ///
    /// # 契約
    /// - 後: 前の再生を中断し、`notify` があれば終わりを知らせる。一度だけ鳴らすために開いた装置は、映像と音のスレッドが閉じる @test(prop_positions_stay_in_the_file)
    pub fn stop(&mut self, notify: Option<Hwnd>, now: Instant, effects: &mut Effects) {
        self.advance(now, effects);
        let at = self.position(now);
        self.halt(at, effects);
        if self.deck.once {
            effects.0.push(Effect::Wake);
        }
        effects.0.extend(notify.map(|target| Effect::Notify { target, notice: Notice::Finished, id: self.id }));
    }

    /// 一時停止する。
    ///
    /// # Errors
    ///
    /// 止まっていれば MCIERR_NONAPPLICABLE_FUNCTION。
    ///
    /// # 契約
    /// - 後: 鳴っていれば今の位置で一時停止する。一時停止していれば何も変えない @test(prop_positions_stay_in_the_file)
    pub fn pause(&mut self, now: Instant, effects: &mut Effects) -> Result<(), Code> {
        self.advance(now, effects);
        let at = self.position(now);
        let mut player = self.deck.player();
        let paused = player.pause(at);
        self.deck.keep(player);
        paused
    }

    /// 一時停止を解く。
    ///
    /// # Errors
    ///
    /// 止まっていれば MCIERR_NONAPPLICABLE_FUNCTION。
    ///
    /// # 契約
    /// - 後: 一時停止していれば続きから鳴り、映像と音のスレッドを起こす。鳴っていれば何も変えない @test(prop_positions_stay_in_the_file)
    pub fn resume(&mut self, now: Instant, effects: &mut Effects) -> Result<(), Code> {
        self.advance(now, effects);
        let mut player = self.deck.player();
        let resumed = player.resume(now);
        self.deck.keep(player);
        match resumed? {
            Resumed::Started => effects.0.push(Effect::Wake),
            Resumed::Already => {}
        }
        Ok(())
    }

    /// 位置を `goal` に変える。
    ///
    /// # Errors
    ///
    /// 範囲の誤りは [`Deck::goal`] の答え。
    ///
    /// # 契約
    /// - 後: 前の再生を中断し、行き先で止まる @test(prop_positions_stay_in_the_file)
    pub fn seek(&mut self, goal: Goal, now: Instant, effects: &mut Effects) -> Result<(), Code> {
        self.advance(now, effects);
        let at = self.deck.goal(goal)?;
        self.halt(at, effects);
        Ok(())
    }

    /// 装置を閉じる前の止め方 (表から外すのと資源を手放すのは呼び手)。
    ///
    /// # 契約
    /// - 後: 今の位置で止まり、音の流れも待っている知らせも無い @test(prop_a_played_deck_is_closed_and_tells_once)
    pub fn close(&mut self, now: Instant, effects: &mut Effects) {
        self.advance(now, effects);
        let at = self.position(now);
        self.halt(at, effects);
    }

    /// 一度だけ鳴らすために開いた装置が、止まっていて閉じる番か。
    ///
    /// # 契約
    /// - 後: 一度だけの装置で止まっていれば真 @test(prop_positions_stay_in_the_file)
    #[must_use]
    pub const fn finished_once(&self) -> bool {
        self.deck.once && matches!(self.deck.travel, Travel::Stopped { .. })
    }
}
