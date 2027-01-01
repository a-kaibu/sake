//! 描画先の状態。描画先は一つの装置を持ち、装置の描画先は工場と装置の文脈から作る。

use sake_save::Save;
use sake_vector::cover::device;
use sake_vector::form::{DPI, Format, IGNORED};
use sake_vector::image::Area;
use sake_vector::matrix::IDENTITY;
use sake_vector::blend::Blend;
use sake_vector::paint::{Canvas, Placed, Source};
use sake_vector::queue::{Queue, Step};
use sake_vector::real::Real;
use sake_vector::scene::Scene;

use crate::cases::D2d1Case;
use crate::query::Controls;
use crate::state::{Modes, State};

pub mod clips;
mod occlusion;
pub use occlusion::Occlusion;
#[cfg(test)]
mod tests;

/// 描画の状態の記述を渡さないときの状態: 滑らかさと印は 0、変換は単位行列。
pub const PLAIN_STATE: [u32; 12] = {
    let one = Real::ONE.bits();
    [0, 0, 0, 0, 0, 0, one, 0, 0, one, 0, 0]
};

/// 描く先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// ウィンドウ。
    Window {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// ウィンドウの番号。
        hwnd: u32,
        /// 大きさを変えるのに失敗して、描いた物を見せられないか。
        lost: bool,
        /// CheckWindowState が答える隠れ方。
        occlusion: Occlusion,
        /// 描いた画素を持つビットマップのポインタ。誤りの無い EndDraw がウィンドウへ見せる。
        bitmap: u32,
    },
    /// ビットマップのポインタ。
    Bitmap(u32),
    /// 装置の文脈。描く先は無い。
    Context,
    /// 描く先の描画命令の記録のポインタ。
    Recording(u32),
    /// 描く先のビットマップ (面のビットマップ) のある装置の文脈。
    Bound(u32),
    /// WIC のビットマップの描画先。
    Wic {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// WIC のビットマップ (参照を一つ持つ)。
        source: u32,
        /// 描いた画素を持つビットマップのポインタ。
        bitmap: u32,
        /// 描いている間に持つロック。
        held: Option<crate::wictarget::Held>,
    },
    /// DC の描画先。
    Dc {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// 結び付けた DC。結び付けていなければ 0。
        dc: u32,
        /// 結び付けた長方形の左上。
        origin: [i32; 2],
        /// 描いた画素を持つビットマップのポインタ。結び付けていなければ 0。
        bitmap: u32,
    },
}

impl Place {
    /// 描く先のビットマップのポインタ。
    ///
    /// # 契約
    /// - 後: 描く先の無い文脈と、結び付けていない DC の描画先の他は、画素を持つビットマップ @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    #[must_use]
    pub const fn bitmap(&self) -> Option<u32> {
        match self {
            Place::Dc { bitmap: 0, .. } | Place::Context | Place::Recording(_) => None,
            Place::Window { bitmap, .. } | Place::Dc { bitmap, .. } | Place::Wic { bitmap, .. } | Place::Bitmap(bitmap) | Place::Bound(bitmap) => Some(*bitmap),
        }
    }

    /// 描画先の持つ、装置の参照の数。合わせた描画先でないものは、装置の上の全てで更に 2 を分け持つ ([`Place::shares_device`])。
    pub const DEVICE_REFS: usize = 3;

    /// 装置の上で一つでも生きていれば、装置の参照を 2 つ多く持つ描画先か。
    ///
    /// # 契約
    /// - 後: 合わせた描画先の他は `true` @kani(d2d_places) @test(sake::guests d2dnewiid::the_default_host_matches_windows)
    #[must_use]
    pub const fn shares_device(&self) -> bool {
        !matches!(self, Place::Bitmap(_))
    }
}

/// IsSupported が答える、描画先の種類と使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Support {
    /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
    pub kind: u32,
    /// 頼める使い方 (D2D1_RENDER_TARGET_USAGE) の旗。
    pub usage: u32,
}

/// D2D1_RENDER_TARGET_USAGE_FORCE_BITMAP_REMOTING。
const REMOTING: u32 = 1;
/// D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE。
const GDI: u32 = 2;

impl Support {
    /// DC の描画先は、GDI と合わせることをいつも頼める。
    ///
    /// # 契約
    /// - 後: 使い方に GDI と合わせる旗が加わる @test(sake_d2d1_core::canvases::tests::dc_and_child_targets_change_the_usage) @test(sake::guests d2dfail::the_default_host_matches_windows)
    #[must_use]
    pub const fn dc(self) -> Support {
        Support { usage: self.usage | GDI, ..self }
    }

    /// 合わせた描画先は、ビットマップを送る使い方を親から受け継ぎ、GDI と合わせることは自分で頼む (`gdi`)。
    ///
    /// # 契約
    /// - 後: 使い方は親のビットマップを送る旗と、`gdi` なら GDI と合わせる旗 @test(sake_d2d1_core::canvases::tests::dc_and_child_targets_change_the_usage) @test(sake::guests d2dfail::the_default_host_matches_windows)
    #[must_use]
    pub const fn child(self, gdi: bool) -> Support {
        let child = Support { usage: self.usage & REMOTING, ..self };
        if gdi { child.dc() } else { child }
    }
}

/// 描画先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 作った工場のポインタ。
    pub factory: u32,
    /// 描く先。
    pub place: Place,
    /// 描く画素の幅と高さ。
    pub pixels: [u32; 2],
    /// 描く画素の形式。
    pub format: Format,
    /// 横と縦の一インチの点の数。
    pub dots: [Real; 2],
    /// 変換と滑らかさと印。
    pub state: State,
    /// 描く一枚の状態。
    pub scene: Scene,
    /// まだ画素にしていない命令。
    pub queue: Queue,
    /// 混ぜ方と長さの単位。
    pub modes: Modes,
    /// SetRenderingControls の描き方。
    pub controls: Controls,
    /// SetTextRenderingParams の描画の設定 (無ければ 0)。参照を二つ持つ。
    pub params: u32,
    /// BeginDraw で使い始めた描画の設定 (無ければ 0)。別の設定で描き始めるまで参照を一つ持つ。
    pub cached: u32,
    /// Flush か EndDraw まで持つレイヤーの参照。積むたびに同じポインタが二つ並ぶ。
    pub held: Vec<u32>,
    /// 参照を持つ間に積んだレイヤーと、その中身を描いた画素の範囲。
    pub layers: Vec<(u32, Area)>,
    /// IsSupported の答え方を測った描画先 (ウィンドウ、DC、合わせた描画先) の種類と使い方。
    pub support: Option<Support>,
}


impl Target {
    /// 作った直後の描画先。
    ///
    /// # 契約
    /// - 後: 変換は単位行列、滑らかさと印は 0 で、描いている間でない @test(sake::guests d2dtarget::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(factory: u32, place: Place, (pixels, format): ([u32; 2], Format), dots: [Real; 2]) -> Target {
        Target { factory, place, pixels, format, dots, state: State::new(PLAIN_STATE), scene: Scene::new(), queue: Queue::new(), modes: Modes::PLAIN, controls: Controls::FIRST, params: 0, cached: 0, held: Vec::new(), layers: Vec::new(), support: None }
    }
}

impl Target {
    /// 誤り `code` を、今の印で覚える。
    ///
    /// # 契約
    /// - 後: 覚えた誤りが無ければ `code` を覚える @test(sake::guests d2dbegin::the_default_host_matches_windows)
    pub fn record(&mut self, code: u32) {
        self.scene.record(code, self.state.tags);
    }

    /// 描く方法が使う一インチの点の数。長さの単位が画素なら 96 (guest/d2dmodes.golden)。
    ///
    /// # 契約
    /// - 後: 単位が画素なら 96、他は描画先の点の数 @test(sake_d2d1_core::canvases::tests::pixel_units_ignore_the_dots)
    #[must_use]
    pub const fn drawing_dots(&self) -> [Real; 2] {
        if self.modes.pixels() { [DPI; 2] } else { self.dots }
    }

    /// 描く命令を、今の混ぜ方で足す。上に重ねる代わりの混ぜ方は、透けを見ない描画先の一色の塗りと切り抜きと Clear を描く。
    /// 縁をぼかす塗りのうち、ADD と MAX はどの形も、MIN は縁が横と縦の向きの長方形が実機と合う (guest/d2dmodes.c)。
    ///
    /// # 契約
    /// - 拒む: 上に重ねる代わりの混ぜ方の、測っていない命令と描画先は `UnmeasuredModes`
    /// - 後: 命令が溜めた命令の終わりにある。塗る命令は混ぜ方を持つ @test(sake_d2d1_core::canvases::tests::blends_change_only_fills) @test(sake::guests d2dmodes::the_default_host_matches_windows)
    pub fn add(&mut self, step: Step) -> Result<(), D2d1Case> {
        if matches!(self.place, Place::Recording(_)) {
            return Err(D2d1Case::UnmeasuredList);
        }
        let Some(blend) = self.modes.blend() else {
            self.queue.add(step);
            return Ok(());
        };
        let step = match step {
            Step::Fill(placed, source) if self.mixes(blend, &placed, &source) => Step::Mixed(blend, placed, source),
            step @ (Step::Clear(..) | Step::Push(_) | Step::Pop) => step,
            Step::Fill(..) | Step::Mixed(..) | Step::PushLayer(_) | Step::PopLayer | Step::Letters(_) | Step::Stamps(_) | Step::Blit(_) => return Err(D2d1Case::UnmeasuredModes),
        };
        self.queue.add(step);
        Ok(())
    }

    /// 混ぜ方 `blend` の塗り `placed` を、`source` で描けるか。
    ///
    /// # 契約
    /// - 後: 透けを見ない描画先の一色の塗り。COPY は縁をぼかさない時、MIN はそれか横と縦の向きの長方形の時 @test(sake_d2d1_core::canvases::tests::blends_change_only_fills) @test(sake::guests d2dmodes::the_default_host_matches_windows)
    const fn mixes(&self, blend: Blend, placed: &Placed, source: &Source) -> bool {
        let sharp = self.state.smoothing != 0;
        let shaped = match blend {
            Blend::Copy => sharp,
            Blend::Min => sharp || placed.upright(),
            Blend::Add | Blend::Max => true,
        };
        shaped && self.format.alpha == IGNORED && matches!(source, Source::Solid(_))
    }

    /// 次の命令の描く決まり。
    ///
    /// # 契約
    /// - 後: 残っている切り抜きの中に、今の変換と滑らかさで描く @test(sake::guests d2dpaint::the_default_host_matches_windows)
    #[must_use]
    pub fn canvas(&self) -> Canvas {
        let world = self.state.matrix.map(Real::from_bits);
        let matrix = device(world, self.drawing_dots());
        let scale = device(IDENTITY, self.drawing_dots());
        Canvas { pixels: self.pixels, area: self.queue.room(Area::whole(self.pixels.into())), matrix, world, scale, smooth: self.state.smoothing == 0 }
    }
}
