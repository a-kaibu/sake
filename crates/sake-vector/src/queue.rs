//! まだ画素にしていない描く命令の並び。
//!
//! Direct2D は描く命令を溜め、Flush か EndDraw か CopyFromRenderTarget で初めて画素にする (guest/d2dorder.golden の pending.* の行)。
//! 命令は、使う色とビットマップの画素を呼ばれたときのまま持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::blend::Blend;
use super::blit::Blit;
use super::image::{Area, Image, Pixel};
use super::form::PREMULTIPLIED;
use super::layer::Layer;
use super::letters::{Letters, Stamps};
use super::paint::{Clip, Placed, Source, wash};

#[cfg(test)]
mod tests;

/// 描く命令。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 範囲の全てを一つの色にする。
    Clear(Pixel, Area),
    /// 長方形を塗る。
    Fill(Placed, Box<Source>),
    /// 長方形や図形を、重ねる代わりの混ぜ方で塗る。
    Mixed(Blend, Placed, Box<Source>),
    /// 切り抜きを積む。
    Push(Clip),
    /// 一番内側の切り抜きを外し、滑らかな縁を積む前の画素と混ぜる。
    Pop,
    /// レイヤーを積む。描ける範囲を透けた黒にする。
    PushLayer(Box<Layer>),
    /// 一番内側のレイヤーを外し、積む前の画素に重ねる。
    PopLayer,
    /// 字の画素を重ねる。
    Letters(Letters),
    /// 色が画素ごとに違う字の画素を重ねる。
    Stamps(Stamps),
    /// 整数の位置のビットマップを重ね方の式で重ねる。
    Blit(Box<Blit>),
}

/// 描く命令と、それが描く範囲を決める切り抜き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Queue {
    /// 全ての命令を終えたときに積んでいる切り抜き (後が内側)。EndDraw までに外さなかった物は、次の一枚にも残る。
    clips: Vec<Clip>,
    /// まだ画素にしていない命令。
    steps: Vec<Step>,
    /// 画素にした命令の積んだ物。
    held: Vec<Held>,
    /// 全ての命令を終えたときに積んでいるレイヤーの数。
    layers: usize,
    /// 次に画素にするとき、先に戻す透けの扱い (外さずに捨てたレイヤーの、積む前の扱い)。
    restored: Option<u32>,
}

/// 画素にした命令の積んだ物と、外すときに要る画素。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Held {
    /// 切り抜きと、滑らかな切り抜きなら積む前の画素。
    Clip(Clip, Option<Image>),
    /// レイヤーと、積む前の画素。
    Layer(Box<Layer>, Image),
}

/// 積んだ物の、一番内側の切り抜き。
fn inner_clip(held: &[Held]) -> Option<&Clip> {
    held.iter().rev().find_map(|held| match held {
        Held::Clip(clip, _) => Some(clip),
        Held::Layer(..) => None,
    })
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
        Queue { clips: Vec::new(), steps: Vec::new(), held: Vec::new(), layers: 0, restored: None }
    }

    /// 次の命令が、範囲 `whole` のうち描ける範囲。
    ///
    /// # 契約
    /// - 後: 一番内側の切り抜きの範囲。切り抜きが無ければ `whole` @test(sake::guests d2dorder::the_default_host_matches_windows)
    pub fn room(&self, whole: Area) -> Area {
        self.clips.last().map(Clip::area).absent(Absent::Empty, whole)
    }

    /// 次の命令がレイヤーの中か。
    ///
    /// # 契約
    /// - 後: 積んで外していないレイヤーがあれば `true` @test(sake::guests d2dlayer::the_default_host_matches_windows)
    #[must_use]
    pub const fn layered(&self) -> bool {
        self.layers != 0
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
    pub fn add(&mut self, step: Step) {
        match &step {
            Step::Push(clip) => self.clips.push(clip.clone()),
            Step::Pop => drop(self.clips.pop()),
            Step::PushLayer(_) => self.layers = self.layers.saturating_add(1),
            Step::PopLayer => self.layers = self.layers.saturating_sub(1),
            Step::Clear(..) | Step::Fill(..) | Step::Mixed(..) | Step::Letters(_) | Step::Stamps(_) | Step::Blit(_) => {}
        }
        self.steps.push(step);
    }

    /// 溜めた命令を全て `image` に描く。
    ///
    /// # 契約
    /// - 後: 命令を足した順に描いた画素。並びは空になり、切り抜きは残る @test(sake::guests d2dorder::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Image))]
    pub fn run(&mut self, image: &mut Image) {
        if let Some(alpha) = self.restored.take() {
            image.take_alpha(alpha);
        }
        for step in core::mem::take(&mut self.steps) {
            match step {
                Step::Clear(color, area) => wash(image, area, color),
                Step::Fill(placed, source) => placed.fill(image, &source),
                Step::Mixed(blend, placed, source) => placed.mix(image, &source, blend),
                Step::Letters(letters) => letters.lay(image),
                Step::Stamps(stamps) => stamps.lay(image),
                Step::Blit(blit) => blit.lay(image),
                Step::Push(clip) => {
                    let before = clip.smooth().then(|| image.crop(clip.area()));
                    self.held.push(Held::Clip(clip, before));
                }
                Step::PushLayer(layer) => {
                    let saved = image.clone();
                    // 透けを見ない描画先も、レイヤーの中は透けを持つ。
                    image.take_alpha(PREMULTIPLIED);
                    wash(image, layer.area, [0; 4]);
                    self.held.push(Held::Layer(layer, saved));
                }
                // 積んだ物の種類は [`Scene`](super::scene::Scene) が確かめてから、外す命令を足す。
                Step::Pop | Step::PopLayer => match self.held.pop() {
                    Some(Held::Clip(clip, Some(before))) => clip.finish(image, &before, inner_clip(&self.held)),
                    Some(Held::Layer(layer, saved)) => layer.finish(image, &saved),
                    Some(Held::Clip(_, None)) | None => {}
                },
            }
        }
    }

    /// 積んだまま残ったレイヤーを、重ねずに捨てる。画素は中身を描いた面のまま (guest/d2dlayer.golden の layer.unbalanced)。
    ///
    /// # 契約
    /// - 前: [`Queue::run`] の直後 @caller
    /// - 後: レイヤーは無く、`image` の透けの扱いは積む前のまま。切り抜きは残る @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub fn close_layers(&mut self, image: &mut Image) {
        if let Some(alpha) = self.outermost_alpha() {
            image.take_alpha(alpha);
        }
        self.held.retain(|held| matches!(held, Held::Clip(..)));
        self.layers = 0;
    }

    /// 一番外のレイヤーを積む前の透けの扱い。
    fn outermost_alpha(&self) -> Option<u32> {
        self.held.iter().find_map(|held| match held {
            Held::Layer(_, saved) => Some(saved.format().alpha),
            Held::Clip(..) => None,
        })
    }

    /// 積んだ切り抜きの全てを、画素を混ぜずに捨てる。
    ///
    /// # 契約
    /// - 前: [`Queue::run`] の直後 @caller
    /// - 後: 切り抜きも命令も無い @test(sake::guests d2dorder::the_default_host_matches_windows)
    pub fn abandon(&mut self) {
        let restored = self.outermost_alpha().or(self.restored);
        *self = Queue { restored, ..Queue::new() };
    }
}
