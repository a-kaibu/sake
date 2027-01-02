//! 描く先 (GpGraphics) の状態と、設定の替え方、保存と入れ物 (guest/gdipgfx.golden、guest/gdipstate.golden)。

mod place;
pub use place::Space;
#[cfg(test)]
mod tests;

use crate::arithmetic::Arithmetic;
use crate::loaded::Resolution;
use sake_save::Save;
use sake_vector::real::Real;

use crate::clip::Area;
use crate::matrix::Matrix;
use crate::page::{Page, Unit};
use crate::states::{Kind, Stack};
use crate::status::Status;

/// 描いた画素の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Target {
    /// 絵のポインタ。
    Image(u32),
    /// GDI の DC。
    Dc(u32),
    /// ウィンドウ。0 は画面。
    Window(u32),
}

/// 描く先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Graphics {
    /// 画素の行き先。
    pub target: Target,
    /// 長さの単位と倍率。
    pub page: Page,
    /// 色の混ぜ方の質 (`CompositingQuality`)。
    pub quality: u32,
    /// 補間の仕方 (`InterpolationMode`)。3 から 7。
    pub interpolation: u32,
    /// 縁の滑らかさ (`SmoothingMode`)。3 から 5。
    pub smoothing: u32,
    /// 文字の滑らかさ (`TextRenderingHint`)。0 から 5。
    pub hint: u32,
    /// 文字の濃さの強め方 (`TextContrast`)。0 から 12。
    pub contrast: u32,
    /// 画素の中心のずらし方 (`PixelOffsetMode`)。0 から 4。
    pub offset: u32,
    /// 網かけと誤差の散らしの原点。
    pub origin: [u32; 2],
    /// 保存した設定と、開いている入れ物。
    states: Stack<Settings>,
    /// ワールド変換。
    pub world: Matrix,
    /// 切り抜きの領域 (装置の画素)。
    pub clip: Area,
    /// 開いている入れ物の外の切り抜き。`clip` と重ねて描く。
    pub outer: Area,
    /// 開いている入れ物の外の変換 (移動は画素)。
    pub base: Matrix,
    /// 合成の仕方 (`CompositingMode`)。1 (SourceCopy) は筆の色で置き換える。
    pub mode: u32,
    /// 作ったときの DC の切り抜き。後で DC に選ぶ切り抜きは、描くのにも見える範囲にも効かない。
    pub device: Area,
    /// 描く先の dpi。作ったときの絵の解像度で、画面の DC と窓は 96 (guest/gdipraw.golden)。
    pub dpi: Resolution,
}

/// 保存と入れ物が覚えて戻す設定。描く関数もこれを読む。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Settings {
    /// 長さの単位と倍率。
    pub page: Page,
    /// 色の混ぜ方の質 (`CompositingQuality`)。
    pub quality: u32,
    /// 補間の仕方 (`InterpolationMode`)。
    pub interpolation: u32,
    /// 縁の滑らかさ (`SmoothingMode`)。
    pub smoothing: u32,
    /// 文字の滑らかさ (`TextRenderingHint`)。
    pub hint: u32,
    /// 文字の濃さの強め方 (`TextContrast`)。
    pub contrast: u32,
    /// 画素の中心のずらし方。
    pub offset: u32,
    /// 網かけと誤差の散らしの原点。
    pub origin: [u32; 2],
    /// ワールド変換。
    pub world: Matrix,
    /// 切り抜きの領域。
    pub clip: Area,
    /// 開いている入れ物の外の切り抜き。
    pub outer: Area,
    /// 開いている入れ物の外の変換 (移動は画素)。
    pub base: Matrix,
    /// 合成の仕方 (`CompositingMode`)。
    pub mode: u32,
}

impl Settings {
    /// 描いてよい画素。
    #[must_use]
    pub fn seen(&self) -> Area {
        self.outer.met(&self.clip)
    }
}

impl Graphics {
    /// 始めの設定の描く先。
    ///
    /// # 契約
    /// - 後: 単位は Display、倍率は 1、補間は Bilinear、縁は滑らかにせず、コントラストは 4、他は 0 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub fn on(target: Target) -> Graphics {
        Graphics { target, page: Page::FIRST, quality: 0, interpolation: 3, smoothing: 3, hint: 0, contrast: 4, offset: 0, origin: [0, 0], states: Stack::new(), world: Matrix::IDENTITY, clip: Area::everything(), outer: Area::everything(), base: Matrix::IDENTITY, mode: 0, device: Area::everything(), dpi: Resolution::SCREEN }
    }

    /// 単位の番号 `unit` の長さの画素の数が分かるか。解像度が画面と違う絵の描く先では、一インチの数を持つ単位は扱わない。
    ///
    /// # 契約
    /// - 後: 画面と同じ解像度か、一インチの数を持たない単位なら真 @proptest(sake_gdiplus_rules::graphics::tests::only_a_physical_unit_needs_the_screen)
    #[must_use]
    pub fn converts(&self, unit: u32) -> bool {
        self.dpi.is_screen() || Unit::of(unit).and_then(Unit::per_inch).is_none()
    }

    /// 今の設定。
    #[must_use]
    pub fn settings(&self) -> Settings {
        let Graphics { page, quality, interpolation, smoothing, hint, contrast, offset, origin, world, base, mode, .. } = *self;
        Settings { page, quality, interpolation, smoothing, hint, contrast, offset, origin, world, clip: self.clip.clone(), outer: self.outer.clone(), base, mode }
    }

    /// 設定を `held` にする。
    fn take(&mut self, held: Settings) {
        let Settings { page, quality, interpolation, smoothing, hint, contrast, offset, origin, world, clip, outer, base, mode } = held;
        self.mode = mode;
        (self.world, self.clip, self.outer, self.base) = (world, clip, outer, base);
        (self.page, self.quality, self.interpolation, self.smoothing) = (page, quality, interpolation, smoothing);
        (self.hint, self.contrast, self.offset, self.origin) = (hint, contrast, offset, origin);
    }
}

impl Graphics {
    /// 補間の仕方を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub const fn set_interpolation(&mut self, value: u32) -> Result<(), Status> {
        self.interpolation = match value {
            0 | 1 => 3,
            2 => 7,
            3..=7 => value,
            8.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 縁の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub const fn set_smoothing(&mut self, value: u32) -> Result<(), Status> {
        self.smoothing = match value {
            0 | 1 => 3,
            2 => 4,
            3..=5 => value,
            6.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 画素の中心のずらし方を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub const fn set_offset(&mut self, value: u32) -> Result<(), Status> {
        if value > 4 {
            return Err(Status::InvalidParameter);
        }
        self.offset = value;
        Ok(())
    }

    /// 文字の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub const fn set_hint(&mut self, value: u32) -> Result<(), Status> {
        if value > 5 {
            return Err(Status::InvalidParameter);
        }
        self.hint = value;
        Ok(())
    }

    /// 文字の濃さの強め方を替える。
    ///
    /// # 契約
    /// - 拒む: 12 より大きければ InvalidParameter
    /// - 後: その値を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub const fn set_contrast(&mut self, value: u32) -> Result<(), Status> {
        if value > 12 {
            return Err(Status::InvalidParameter);
        }
        self.contrast = value;
        Ok(())
    }

    /// 長さの単位を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号の単位を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub fn set_unit(&mut self, value: u32) -> Result<(), Status> {
        self.page.unit = Unit::of(value).ok_or(Status::InvalidParameter)?;
        Ok(())
    }

    /// 倍率を替える。
    ///
    /// # 契約
    /// - 拒む: [`Page::accepts`] の拒む倍率なら InvalidParameter
    /// - 後: その倍率を持つ @test(sake_gdiplus_rules::graphics::tests::a_setting_is_kept_or_refused)
    #[flux_rs::spec(fn(&mut Self, Real) -> Result<(), Status>)]
    pub const fn set_scale(&mut self, value: Real) -> Result<(), Status> {
        if !Page::accepts(value) {
            return Err(Status::InvalidParameter);
        }
        self.page.scale = value;
        Ok(())
    }
}

impl Graphics {
    /// 今の設定を番号 `id` で保存する。
    pub fn save(&mut self, id: u32) {
        let held = self.settings();
        self.states.push(id, Kind::Saved, held);
    }

    /// 番号 `id` の入れ物を開ける。中は描き方を始めの設定にする。描く先と原点は外のまま。中の切り抜きは限り無しで、外の切り抜きと重ねて描く。
    /// 外の変換は中の描画に掛かり続ける。
    ///
    /// # 契約
    /// - 後: 単位と倍率と描き方は [`Graphics::on`] のもので、原点は変わらない @test(sake::guests gdipstate::the_default_host_matches_windows)
    pub fn open(&mut self, id: u32, arithmetic: Arithmetic) {
        let base = arithmetic.contained(&self.world, &self.base, self.page.dots_in(arithmetic));
        self.open_under(id, base);
    }

    /// 番号 `id` の入れ物を、外の変換 (移動は画素) を `base` にして開ける。
    pub fn open_under(&mut self, id: u32, base: Matrix) {
        let held = self.settings();
        let (outer, origin) = (held.seen(), held.origin);
        self.states.push(id, Kind::Contained, held);
        let fresh = Graphics::on(self.target).settings();
        self.take(Settings { origin, outer, ..fresh });
        self.base = base;
    }

    /// 番号 `id` の `kind` の積みを戻す。無ければ何も起きない。
    pub fn close(&mut self, id: u32, kind: Kind) {
        if let Some(held) = self.states.pop(id, kind) {
            self.take(held);
        }
    }
}
