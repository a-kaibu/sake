//! 開いた動画の装置の再生・停止・進め方。装置を書き換え、呼び手がすることを順に返す ([`Effects`])。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mcipause.golden・mcivideo.golden)。待っている知らせは、鳴らし直す・止める・閉じる
//! ときに中断として届く。

use kome::{Duration, Instant};
use sake_host::{FoldedPath, Sound};
use sake_mpeg1::Broken;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::{ClockEnd, Movie};
use super::motion::{Motion, Replay, Waiting};
use super::query::TimeFormat;
use crate::effect::{Effect, Effects};
use crate::mci::Notice;
use crate::wave::transport::{sound, stream};

#[cfg(test)]
mod tests;

/// 再生を始めた時刻に終わりを見たとき、次に進めるまでの間。
const STARTED_TICK: Duration = Duration::from_nanos(1_000_000);

/// 動画を進められない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// 復号できない中身。
    Broken,
    /// 次に進める時刻が時計を越える。
    ClockEnd,
}

/// 映す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stage {
    /// ゲストが渡したウィンドウ。
    pub target: Hwnd,
    /// その子の、映すウィンドウ。
    pub screen: Hwnd,
}

/// 開いた動画の装置。
#[derive(Debug, Save)]
pub struct Device {
    /// 装置の番号。
    pub id: u32,
    /// 開いたファイル。
    pub path: FoldedPath,
    /// 頭から再生する動画 (巻き戻すときに写す)。
    pub start: Movie,
    /// 再生の途中の動画。
    pub movie: Movie,
    /// 再生の状態。
    pub motion: Motion,
    /// 位置と長さの単位。
    pub format: TimeFormat,
    /// 進んでいる再生の、終わりの位置を決める単位 (再生を始めたときの単位)。
    pub ends: TimeFormat,
    /// 再生し終えたときに知らせるウィンドウ。
    pub notify: Option<Hwnd>,
    /// 映す所。
    pub stage: Option<Stage>,
    /// 音の流れを開いている。
    pub sounding: bool,
}

impl Device {
    /// 番号 `id` の、頭で止まっている装置。
    ///
    /// # 契約
    /// - 後: 時刻 0 で止まり、単位がミリ秒で、映す所も知らせも無い @test(prop_a_played_movie_ends_and_tells_once)
    #[must_use]
    pub fn new(id: u32, path: FoldedPath, movie: Movie) -> Device {
        let motion = Motion::Stopped { at: Duration::from_nanos(0) };
        Device { id, path, movie: movie.clone(), start: movie, motion, format: TimeFormat::default(), ends: TimeFormat::default(), notify: None, stage: None, sounding: false }
    }

    /// 開いている音の流れを閉じる。
    ///
    /// # 契約
    /// - 後: 音の流れを開いていない。開いていたなら閉じる知らせを一つ出す @test(prop_a_played_movie_ends_and_tells_once)
    pub fn silence(&mut self, effects: &mut Effects) {
        if std::mem::take(&mut self.sounding) {
            effects.0.push(Effect::Sound(Sound::Close { stream: stream(self.id) }));
        }
    }

    /// `target` へ `notice` を届ける。
    fn tell(&self, target: Hwnd, notice: Notice, effects: &mut Effects) {
        effects.0.push(Effect::Notify { target, notice, id: self.id });
    }

    /// 待っている知らせを `notice` として届ける。
    ///
    /// # 契約
    /// - 後: 待っている知らせが無い。あったなら `notice` を届ける @test(prop_stopping_and_pausing_keep_the_position)
    pub fn release_notice(&mut self, notice: Notice, effects: &mut Effects) {
        if let Some(target) = self.notify.take() {
            self.tell(target, notice, effects);
        }
    }

    /// 動画を今まで進める: 替わった絵を映し、鳴った音をホストへ渡す。終わりなら止めて知らせる。
    ///
    /// # 契約
    /// - 拒む: 復号できない所に来るか、次の時刻が時計を越えれば [`Stuck`]
    /// - 後: 進んでいれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(prop_a_played_movie_ends_and_tells_once)
    /// - 失敗: 変えうる self — 復号できない所の手前まで進む
    ///
    /// # Errors
    ///
    /// 復号できない中身か、時計の終わり。
    pub fn advance(&mut self, now: Instant, effects: &mut Effects) -> Result<Option<Instant>, Stuck> {
        if !matches!(self.motion, Motion::Playing { .. }) {
            return Ok(None);
        }
        let at = self.motion.position(now);
        let step = match self.movie.step(at) {
            Ok(step) => step,
            Err(Broken::Cut | Broken::Code | Broken::Header | Broken::Order) => return Err(Stuck::Broken),
        };
        if let (Some(picture), Some(stage)) = (&step.picture, self.stage) {
            effects.0.push(Effect::Picture { screen: stage.screen, picture: picture.clone() });
        }
        let mut wake = step.wake(at, now);
        // 再生を始めた時刻には終わらない。終わりの位置から始めた再生は、時刻が進むまで再生の状態 (guest/mcipause.golden)。
        if wake == Ok(None) && self.motion.just_started(now) {
            wake = now.checked_add(STARTED_TICK).map(Some).ok_or(ClockEnd);
        }
        if self.sounding && !step.sound.is_empty() {
            effects.0.push(Effect::Sound(Sound::Play { stream: stream(self.id), at: now, bytes: step.sound }));
        }
        if let Some(wake) = wake.map_err(|ClockEnd| Stuck::ClockEnd)? {
            return Ok(Some(wake));
        }
        self.motion = Motion::Stopped { at: self.movie.stop_at(self.ends) };
        self.silence(effects);
        self.release_notice(Notice::Finished, effects);
        Ok(None)
    }

    /// MCI_PLAY の旗の分: 待っている知らせを片付け、MCI_FROM なら頭へ戻し、MCI_NOTIFY なら `callback` を覚える。
    ///
    /// # 契約
    /// - 後: 待っていた知らせは [`Motion::replaying`] のとおり @test(prop_stopping_and_pausing_keep_the_position)
    pub fn replay(&mut self, asked: Replay, callback: Hwnd, effects: &mut Effects) {
        match self.motion.replaying(asked) {
            Waiting::Aborted => self.release_notice(Notice::Aborted, effects),
            Waiting::Superseded => self.release_notice(Notice::Superseded, effects),
            Waiting::Kept => {}
        }
        if asked.from {
            self.movie = self.start.clone();
            self.motion = Motion::Stopped { at: Duration::from_nanos(0) };
        }
        if asked.notify {
            self.notify = Some(callback);
        }
    }

    /// 今の所から再生を進め、`audible` なら音の流れを開いて、映すウィンドウを返す。
    ///
    /// # 契約
    /// - 拒む: 映すウィンドウの無い装置は `None` で何も変えない
    /// - 後: 今の所から進み、映像と音のスレッドを起こす @test(prop_a_played_movie_ends_and_tells_once)
    pub fn proceed(&mut self, now: Instant, audible: bool, effects: &mut Effects) -> Option<Stage> {
        let stage = self.stage?;
        self.motion = self.motion.resumed(now);
        self.ends = self.format;
        if let Some(pcm) = self.movie.sound().filter(|_| audible && !self.sounding) {
            self.sounding = true;
            effects.0.push(Effect::Sound(Sound::Open { stream: stream(self.id), format: sound(pcm) }));
        }
        effects.0.push(Effect::Wake);
        Some(stage)
    }

    /// MCI_PAUSE: 今の所で一時停止する。
    ///
    /// # 契約
    /// - 後: 今の時刻の所で一時停止し、音の流れを閉じる @test(prop_stopping_and_pausing_keep_the_position)
    pub fn pause(&mut self, now: Instant, effects: &mut Effects) {
        self.motion = self.motion.paused(now);
        self.silence(effects);
    }

    /// MCI_PAUSE と MCI_RESUME の MCI_NOTIFY: 待っている知らせを置き換えて、終えたことを直ちに `callback` へ届ける。
    ///
    /// # 契約
    /// - 後: 置き換えた知らせの後に終えた知らせ @test(prop_stopping_and_pausing_keep_the_position)
    pub fn answer_at_once(&mut self, callback: Hwnd, effects: &mut Effects) {
        self.release_notice(Notice::Superseded, effects);
        self.tell(callback, Notice::Finished, effects);
    }

    /// MCI_STOP: 今の所で止め、待っていた知らせを中断として届け、`notify` があれば終わりを知らせる。進んでいたかを返す。
    ///
    /// # 契約
    /// - 後: 今の所で止まり、音の流れも待っている知らせも無い @test(prop_stopping_and_pausing_keep_the_position)
    pub fn stop(&mut self, notify: Option<Hwnd>, now: Instant, effects: &mut Effects) -> bool {
        let moving = matches!(self.motion, Motion::Playing { .. });
        self.motion = Motion::Stopped { at: self.motion.position(now) };
        self.silence(effects);
        self.release_notice(Notice::Aborted, effects);
        if let Some(target) = notify {
            self.tell(target, Notice::Finished, effects);
        }
        moving
    }
}
