//! WAVE の装置の状態。進み方と範囲の規則は [`sake_winmm_core::wave::play`]。

use sake_save::Save;
use kome::{Instant, ObjectId, ThreadId};

use sake::win::args::Hwnd;
use sake_winmm_core::code::Code;
use sake_winmm_core::words::{Goal, Reach};
use sake_winmm_core::unit::Unit;
use sake_winmm_core::wave::clip::Clip;
use sake_winmm_core::wave::play::{self, Player, Segment, Step, Travel};

/// 開いた WAVE のファイル。
#[derive(Debug, Save)]
pub(super) struct Media {
    /// 完全な名前。
    #[save(1)]
    pub full: String,
    /// 中身。
    #[save(2)]
    pub clip: Clip,
}

/// 開いた WAVE の装置。
#[derive(Debug, Save)]
pub(super) struct Deck {
    /// 開いたスレッド。
    #[save(1)]
    pub owner: ThreadId,
    /// 別名 (無ければ開いた名前)。
    #[save(2)]
    pub name: String,
    /// 開いたファイル。
    #[save(3)]
    pub media: Option<Media>,
    /// 位置と長さの単位。
    #[save(4)]
    pub unit: Unit,
    /// 再生の状態。
    #[save(5)]
    pub travel: Travel,
    /// 今の再生の終わりの位置。
    #[save(6)]
    pub end: u32,
    /// ホストへ渡した音の終わりの位置。
    #[save(7)]
    pub heard: u32,
    /// 終わりに知らせるウィンドウ。
    #[save(8)]
    pub notify: Option<Hwnd>,
    /// 音の流れを開いている。
    #[save(9)]
    pub sounding: bool,
    /// 一度だけ鳴らすために開いた (止まったら閉じる)。
    #[save(10)]
    pub once: bool,
    /// 再生の終わりを待つスレッドを起こす資源。
    #[save(11)]
    pub ended: Option<ObjectId>,
}

impl Deck {
    /// 止まっている装置。
    ///
    /// # 契約
    /// - 後: 位置 0 で止まり、単位がミリ秒の装置 @test(sake::guests mciwave::the_default_host_matches_windows)
    pub(super) const fn new(owner: ThreadId, name: String, media: Option<Media>) -> Deck {
        Deck { owner, name, media, unit: Unit::Millis, travel: Travel::Stopped { at: 0 }, end: 0, heard: 0, notify: None, sounding: false, once: false, ended: None }
    }

    /// 再生の進み具合。
    pub(super) const fn player(&self) -> Player {
        Player { travel: self.travel, end: self.end, heard: self.heard }
    }

    /// 進み具合を書き戻す。
    pub(super) const fn keep(&mut self, Player { travel, end, heard }: Player) {
        self.travel = travel;
        self.end = end;
        self.heard = heard;
    }

    /// 時刻 `now` まで進める ([`Player::advance`])。ファイルの無い装置と鳴っていない装置は `None`。
    pub(super) fn advance(&mut self, now: Instant) -> Option<Step> {
        let mut player = self.player();
        let step = player.advance(&self.media.as_ref()?.clip, now)?;
        self.keep(player);
        Some(step)
    }

    /// 時刻 `now` に始める再生の区間 ([`play::range`])。ファイルの無い装置は MCIERR_UNSUPPORTED_FUNCTION。
    pub(super) fn range(&self, reach: Reach, now: Instant) -> Result<Segment, Code> {
        let Some(Media { clip, .. }) = &self.media else { return Err(Code::UnsupportedFunction) };
        play::range(self.unit, clip, self.player().position(clip.pcm, now), reach)
    }

    /// seek の行き先の位置 ([`play::goal`])。ファイルの無い装置は MCIERR_UNSUPPORTED_FUNCTION。
    pub(super) fn goal(&self, goal: Goal) -> Result<u32, Code> {
        let Some(Media { clip, .. }) = &self.media else { return Err(Code::UnsupportedFunction) };
        play::goal(self.unit, clip, goal)
    }
}
