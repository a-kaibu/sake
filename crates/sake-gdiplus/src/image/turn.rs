//! ゲストのメモリの長方形の画素を、色の並びを替えて写す。

use crate::image::sheet::Placed as _;
use sake_gdiplus_rules::pixel::plane::{Corner, Skipped, whole_bytes};
use sake_geom::Point;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use sake_gdiplus_rules::pixel::convert::{self, Way};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::{Chooser, Palette};
use crate::image::sheet::Plane;
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};

/// 写す画素の片側。
#[derive(Debug)]
pub(super) struct Side {
    /// 画素の並び方。
    pub(super) plane: Plane,
    /// 左上の画素。
    pub(super) corner: (u32, u32),
    /// 番号の色を決めるパレット。
    pub(super) palette: Palette,
}

/// 左上 (x, y) の長方形の角。
const fn corner((x, y): (u32, u32)) -> Corner {
    Corner(Point { x, y })
}

/// パレット `palette` の色の並び `from` の画素を、パレットの無い並び `to` で読めるか。
///
/// # 契約
/// - 後: [`convert::turned`] が読む変換を持てば真 @test(sake::guests gdiphbm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
pub(super) fn reads_as(to: PixelFormat, from: (PixelFormat, &Palette)) -> bool {
    convert::turned(Way::Read, from, to, 0, |_| None).is_some()
}

/// `from` の画素を、幅と高さが `size` の長方形だけ `to` へ写す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 変換できる並びの組なら写して真、できなければ何も写さずに偽。行の端のバイトの長方形の外の画素は、同じ並びをバイトの境から読むときは続きの画素を写し、他は変えない。触れられなければ access violation の答え @test(sake::guests gdiplock::the_default_host_matches_windows) @test(sake::guests gdipconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Way, (&Side, &Side), (u32, u32)) -> Result<Result<bool, Reply>, End>)]
pub(super) fn turn_area(ctx: &mut Ctx<'_, '_, Gdiplus>, way: Way, (from, to): (&Side, &Side), (width, height): (u32, u32)) -> Result<Result<bool, Reply>, End> {
    let formats = (from.plane.format, to.plane.format);
    let mut chooser = Chooser::new(&to.palette, formats.1);
    if convert::turned(way, (formats.0, &from.palette), formats.1, 0, |color| chooser.nearest(color)).is_none() {
        return Ok(Ok(false));
    }
    let packed = formats.0.in_byte();
    let whole = way == Way::Read && formats.0 == formats.1 && corner(from.corner).on_byte(packed);
    let width = if whole { whole_bytes(width, packed) } else { width };
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        for line in 0..height {
            let (source, skipped) = from.plane.placed(corner(from.corner).line(line));
            let (target, kept) = to.plane.placed(corner(to.corner).line(line));
            let (skipped, kept) = (Skipped(skipped), Skipped(kept));
            let mut read = vec![0; from.plane.span(skipped.covering(width))];
            let mut row = vec![0; to.plane.span(kept.covering(width))];
            memory.read(source, &mut read)?;
            if formats.1.bits() < 8 {
                memory.read(target, &mut row)?;
            }
            for index in 0..width {
                let value = pixel(formats.0, &read, skipped.at(index));
                if let Some(value) = value.and_then(|value| convert::turned(way, (formats.0, &from.palette), formats.1, value, |color| chooser.nearest(color))) {
                    set_pixel(formats.1, &mut row, kept.at(index), value);
                }
            }
            memory.write(target, &row)?;
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(written).map(|()| true))
}
