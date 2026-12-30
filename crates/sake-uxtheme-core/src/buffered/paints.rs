//! 終えていない描画のバッファの記録。画素と DC そのもの (`S`) は、殻が gdi32 に作る。

use sake_gdi32_core::surface::Layout;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_raster::geom::{Point, Rect};
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::Form;
use crate::cases::UxthemeCase;

/// gdi32 に作ったバッファの、この DLL が使う中身。
pub trait Surface {
    /// バッファの DC のハンドル。
    fn dc(&self) -> u32;
    /// 画素のメモリの先頭。
    fn bits(&self) -> Va;
    /// 画素の並び。
    fn layout(&self) -> Layout;
}

/// 終えていない描画のバッファ。
#[derive(Debug, Save)]
pub struct Paint<S> {
    /// 写す先の DC。
    pub(super) target: u32,
    /// 写す先の論理座標の四角。
    pub(super) area: Rect<i32>,
    /// 写さない四角。
    pub(super) exclude: Option<Rect<i32>>,
    /// 混ぜ方 (BLENDFUNCTION)。
    pub(super) blend: Option<u32>,
    /// 画素の形。
    pub(super) form: Form,
    /// 画素と DC。
    pub(super) surface: S,
}

impl<S> Paint<S> {
    /// 画素と DC を渡す。
    #[must_use]
    pub fn into_surface(self) -> S {
        self.surface
    }

    /// 画素と DC。
    #[must_use]
    pub const fn surface(&self) -> &S {
        &self.surface
    }

    /// 写す先の DC。
    #[must_use]
    pub const fn target(&self) -> u32 {
        self.target
    }

    /// 混ぜ方。
    #[must_use]
    pub const fn blend(&self) -> Option<u32> {
        self.blend
    }

    /// 画素のうち `area` (写す先の論理座標、`None` なら全体) と重なる、バッファの座標の四角。重なりが空なら `None`。
    pub(super) fn part(&self, area: Option<Rect<i32>>) -> Option<Rect<u32>> {
        let part = self.area.overlap(area.absent(Absent::Omitted, self.area))?;
        part.relative_to(Point { x: self.area.left, y: self.area.top })
    }
}

/// 描画のバッファの状態 (プロセスごと)。
#[derive(Debug, Save)]
pub struct Buffered<S> {
    /// BufferedPaintInit の回数から BufferedPaintUnInit の回数を引いた数。BufferedPaintInit も BeginBufferedPaint もまだ呼んでいなければ `None`。
    pub(super) inits: Option<u32>,
    /// 始めたバッファの数 (ハンドルを決める)。
    pub(super) begun: u32,
    /// 終えていないバッファ。
    pub(super) paints: BTreeMap<u32, Paint<S>>,
}

impl<S> Default for Buffered<S> {
    fn default() -> Self {
        Self { inits: None, begun: 0, paints: BTreeMap::new() }
    }
}

impl<S> Buffered<S> {
    /// ハンドル `handle` の終えていないバッファ。NULL なら `None`、知らないハンドルは拒む。
    ///
    /// # Errors
    ///
    /// 知らないハンドル。
    pub fn paint(&self, handle: u32) -> Result<Option<&Paint<S>>, Halt> {
        if handle == 0 {
            return Ok(None);
        }
        self.paints.get(&handle).ok_or(Halt::Refused(UxthemeCase::UnknownPaintBuffer.into())).map(Some)
    }

    /// [`Buffered::take`] で外したバッファを記録へ戻す。
    pub fn put_back(&mut self, handle: u32, paint: Paint<S>) {
        self.paints.insert(handle, paint);
    }

    /// ハンドル `handle` のバッファを記録から外して渡す。
    ///
    /// # Errors
    ///
    /// 知らないハンドル。
    pub fn take(&mut self, handle: u32) -> Result<Paint<S>, Halt> {
        self.paints.remove(&handle).ok_or(Halt::Refused(UxthemeCase::UnknownPaintBuffer.into()))
    }
}
