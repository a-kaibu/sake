//! 領域の 7 個の関数。どの関数も最後のエラーを変えない (guest/gdippen.golden、guest/gdipgfx.golden)。

use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::page::Page;
use sake_gdiplus_rules::region::Region;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{GpGraphics, GpRegion};
use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held, held_mut, refused, words};

#[cfg(test)]
mod tests;

/// 領域の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 領域の表。
    pub regions: &'a mut BTreeMap<u32, Region>,
    /// 描く先の表。
    pub graphics: &'a BTreeMap<u32, Graphics>,
    /// 単精度の計算の丸めの向き。
    pub arithmetic: Arithmetic,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 領域を渡す。
    fn give(&mut self, region: Region, out: HandleOut) -> Result<Answer, Halt> {
        give_to(Shelf { made: &mut *self.made, table: &mut *self.regions }, &mut self.guest, region, out)
    }

    /// ポインタ `rect` の長方形の領域を作り、ポインタを `out` へ書く。数は `real` で読む。
    fn give_rect(&mut self, (rect, out): (Va, HandleOut), real: impl Fn(u32) -> Real) -> Result<Answer, Halt> {
        if let Some(status) = refused(self.running, &[out.at(), rect]) {
            return Ok(answer(status));
        }
        let region = Region::Rect(words::<4>(&mut self.guest, rect)?.map(real));
        self.give(region, out)
    }

    /// 問い合わせる領域と、描く先の単位。
    fn seen(&self, (region, graphics): (GpRegion, GpGraphics), out: Va) -> Result<Result<(&Region, Page), Status>, Halt> {
        if out.get() == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        let region = match held(self.regions, region.0)? {
            Ok(region) => region,
            Err(status) => return Ok(Err(status)),
        };
        let graphics = match held(self.graphics, graphics.0)? {
            Ok(graphics) => graphics,
            Err(status) => return Ok(Err(status)),
        };
        if !graphics.placing().is_identity() {
            return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into()));
        }
        Ok(Ok((region, graphics.page)))
    }

    /// 領域の境の長方形を、`word` で語に直して書く。
    fn tell_bounds(&mut self, seen: (GpRegion, GpGraphics), out: Va, word: fn(Real) -> u32) -> Result<Answer, Halt> {
        let rect = match self.seen(seen, out)? {
            Ok((region, _)) => region.bounds(),
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, rect.map(|value| word(value).to_le_bytes()).as_flattened())?;
        Ok(answer(Status::Ok))
    }
}

/// `GdipCreateRegion(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は限りの無い領域のポインタを書いて Ok @test(sake_gdiplus_core::region::calls::tests::a_region_is_made_and_deleted)
pub fn create_region(mut state: State<'_>, (out,): (HandleOut,)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Region::Everything, out),
    }
}

/// `GdipCreateRegionRect(長方形, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、読み書きできなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL なら InvalidParameter、他は値を確かめずに持つ領域のポインタを書いて Ok @test(sake_gdiplus_core::region::calls::tests::a_region_is_made_and_deleted)
pub fn create_region_rect(mut state: State<'_>, (rect, out): (Va, HandleOut)) -> Result<Answer, Halt> {
    state.give_rect((rect, out), Real::from_bits)
}

/// `GdipCreateRegionRectI(整数の長方形, 出力先)`。
///
/// # 契約
/// - 拒む: [`create_region_rect`] の拒むもの
/// - 後: [`create_region_rect`] と同じで、整数は最も近い REAL に直す @test(sake_gdiplus_core::region::calls::tests::a_region_is_made_and_deleted)
pub fn create_region_rect_i(mut state: State<'_>, (rect, out): (Va, HandleOut)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    state.give_rect((rect, out), |value| arithmetic.whole(value.cast_signed()))
}

/// `GdipDeleteRegion(領域)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 領域が NULL なら InvalidParameter、他は消して Ok @test(sake_gdiplus_core::region::calls::tests::a_region_is_made_and_deleted)
pub fn delete_region(state: State<'_>, (region,): (GpRegion,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.regions, region.0)? {
        return Ok(answer(status));
    }
    state.regions.remove(&region.0);
    Ok(answer(Status::Ok))
}

/// `GdipIsEmptyRegion(領域, 描く先, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、恒等でない変換の下は `TransformedDrawing`
/// - 後: どれかが NULL なら InvalidParameter、他は、描く先の単位で塗ると一つも画素が無いかを書いて Ok @test(sake_gdiplus_core::region::calls::tests::queries_answer_from_the_region)
pub fn is_empty_region(mut state: State<'_>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Answer, Halt> {
    let empty = match state.seen((region, graphics), out)? {
        Ok((region, page)) => region.is_empty(page),
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &u32::from(empty).to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetRegionBounds(領域, 描く先, 長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`is_empty_region`] の拒むもの
/// - 後: どれかが NULL なら InvalidParameter、他は境の長方形を REAL で書いて Ok。描く先の単位にはよらない @test(sake_gdiplus_core::region::calls::tests::queries_answer_from_the_region)
pub fn get_region_bounds(mut state: State<'_>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell_bounds((region, graphics), out, Real::bits)
}

/// `GdipGetRegionBoundsI(領域, 描く先, 整数の長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`is_empty_region`] の拒むもの
/// - 後: [`get_region_bounds`] と同じで、値をそれぞれ [`Real::to_int`] で丸めた整数 @test(sake_gdiplus_core::region::calls::tests::queries_answer_from_the_region)
pub fn get_region_bounds_i(mut state: State<'_>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell_bounds((region, graphics), out, Real::to_int)
}

/// 領域 `region` を `made` に替える。
fn replace(state: State<'_>, region: GpRegion, made: Region) -> Result<Answer, Halt> {
    match held_mut(state.regions, region.0)? {
        Ok(region) => {
            *region = made;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetEmpty(領域)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 領域が NULL なら InvalidParameter、他は空にして Ok @test(sake::guests gdippthr::the_default_host_matches_windows)
pub fn set_empty(state: State<'_>, (region,): (GpRegion,)) -> Result<Answer, Halt> {
    replace(state, region, Region::Rects(Vec::new()))
}

/// `GdipSetInfinite(領域)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 領域が NULL なら InvalidParameter、他は限りの無い領域にして Ok @test(sake::guests gdippthr::the_default_host_matches_windows)
pub fn set_infinite(state: State<'_>, (region,): (GpRegion,)) -> Result<Answer, Halt> {
    replace(state, region, Region::Everything)
}
