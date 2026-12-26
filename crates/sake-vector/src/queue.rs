//! まだ画素にしていない描く命令の並び。
//!
//! Direct2D は描く命令を溜め、Flush か EndDraw か CopyFromRenderTarget で初めて画素にする (guest/d2dorder.golden の pending.* の行)。
//! 命令は、使う色とビットマップの画素を呼ばれたときのまま持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::image::{Area, Image, Pixel};
use super::letters::{Letters, Stamps};
use super::paint::{Clip, Placed, Source, wash};

/// 描く命令。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 範囲の全てを一つの色にする。
    #[save(1)]
    Clear(#[save(1)] Pixel, #[save(2)] Area),
    /// 長方形を塗る。
    #[save(2)]
    Fill(#[save(1)] Placed, #[save(2)] Box<Source>),
    /// 切り抜きを積む。
    #[save(3)]
    Push(#[save(1)] Clip),
    /// 一番内側の切り抜きを外し、滑らかな縁を積む前の画素と混ぜる。
    #[save(4)]
    Pop,
    /// 字の画素を重ねる。
    #[save(5)]
    Letters(#[save(1)] Letters),
    /// 色が画素ごとに違う字の画素を重ねる。
    #[save(6)]
    Stamps(#[save(1)] Stamps),
}

/// 描く命令と、それが描く範囲を決める切り抜き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Queue {
    /// 全ての命令を終えたときに積んでいる切り抜き (後が内側)。EndDraw までに外さなかった物は、次の一枚にも残る。
    #[save(1)]
    clips: Vec<Clip>,
    /// まだ画素にしていない命令。
    #[save(2)]
    steps: Vec<Step>,
    /// 画素にした命令の積んだ切り抜きと、滑らかな切り抜きなら積む前の画素。
    #[save(3)]
    held: Vec<(Clip, Option<Image>)>,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    /// 命令も切り抜きも無い並び。
    ///
    /// # 契約
    /// - 後: 空 @test(sake::guests d2dorder::the_default_host_matches_windows)
    #[must_use]
    pub const fn new() -> Queue {
        Queue { clips: Vec::new(), steps: Vec::new(), held: Vec::new() }
    }

    /// 次の命令が、範囲 `whole` のうち描ける範囲。
    ///
    /// # 契約
    /// - 後: 一番内側の切り抜きの範囲。切り抜きが無ければ `whole` @test(sake::guests d2dorder::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (写すだけ)
    pub fn room(&self, whole: Area) -> Area {
        self.clips.last().map(Clip::area).absent(Absent::Empty, whole)
    }

    /// まだ画素にしていない命令があるか。
    ///
    /// # 契約
    /// - 後: 命令があれば `true` @test(sake::guests d2dswitch::the_default_host_matches_windows)
    #[must_use]
    pub const fn pending(&self) -> bool {
        !self.steps.is_empty()
    }

    /// 命令 `step` を並びの終わりに足す。
    ///
    /// # 契約
    /// - 後: 切り抜きの命令なら [`Queue::room`] も変わる @test(sake::guests d2dorder::the_default_host_matches_windows)
    /// - 変える: self
    pub fn add(&mut self, step: Step) {
        match &step {
            Step::Push(clip) => self.clips.push(clip.clone()),
            Step::Pop => drop(self.clips.pop()),
            Step::Clear(..) | Step::Fill(..) | Step::Letters(_) | Step::Stamps(_) => {}
        }
        self.steps.push(step);
    }

    /// 溜めた命令を全て `image` に描く。
    ///
    /// # 契約
    /// - 後: 命令を足した順に描いた画素。並びは空になり、切り抜きは残る @test(sake::guests d2dorder::the_default_host_matches_windows)
    /// - 変える: self, image
    #[flux_rs::spec(fn(&mut Self, &mut Image))]
    pub fn run(&mut self, image: &mut Image) {
        for step in core::mem::take(&mut self.steps) {
            match step {
                Step::Clear(color, area) => wash(image, area, color),
                Step::Fill(placed, source) => placed.fill(image, &source),
                Step::Letters(letters) => letters.lay(image),
                Step::Stamps(stamps) => stamps.lay(image),
                Step::Push(clip) => {
                    let before = clip.smooth().then(|| image.crop(clip.area()));
                    self.held.push((clip, before));
                }
                Step::Pop => {
                    if let Some((clip, Some(before))) = self.held.pop() {
                        clip.finish(image, &before, self.held.last().map(|(outer, _)| outer));
                    }
                }
            }
        }
    }

    /// 積んだ切り抜きの全てを、画素を混ぜずに捨てる。
    ///
    /// # 契約
    /// - 前: [`Queue::run`] の直後 @caller
    /// - 後: 切り抜きも命令も無い @test(sake::guests d2dorder::the_default_host_matches_windows)
    /// - 変える: self
    pub fn abandon(&mut self) {
        *self = Queue::new();
    }
}
