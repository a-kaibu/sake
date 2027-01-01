//! レイアウトと印の、インクが箱からはみ出す長さ (IDWriteTextLayout::GetOverhangMetrics)。
//!
//! 決まりは Windows 実機 (guest/dwover.golden) で測った:
//! - 字は、描くときの位置 (画素に揃える前) に置いた設計の箱で数える。模した太字と斜体は書体の寸法と同じに広げる。箱の無い字は数えない。
//! - 行の中のオブジェクトは、描くときの箱を GetOverhangMetrics の四つの長さだけ広げて数える。下線と取り消し線は数えない。
//! - 箱が一つも無ければ、原点の点を数える。

#[cfg(test)]
mod tests;

use sake_font::design::Extent;
use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use crate::drawing::{Placement, Stood};
use crate::faces::calls::{broken, file_of};
use crate::simulate::{self, Simulated};

/// レイアウトの座標 (下向きが正) の箱 (左・上・右・下)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkBox {
    /// 箱の四辺。
    pub bounds: [f32; 4],
}

/// インクの箱の並び `boxes` が、原点を左上にした大きさ `sides` の箱からはみ出す長さ (左・上・右・下)。内側に余れば負。
///
/// # 契約
/// - 後: どの箱も、はみ出した長さだけ広げた箱に入る @test(tests::every_box_is_inside_the_overhang)
/// - 後: 箱が無ければ、原点の点のはみ出し @test(tests::no_ink_is_the_origin)
#[must_use]
pub fn overhang(boxes: &[InkBox], [width, height]: [f32; 2]) -> [f32; 4] {
    let found = boxes.iter().map(|one| one.bounds).reduce(|[left, top, right, bottom], [a, b, c, d]| [left.min(a), top.min(b), right.max(c), bottom.max(d)]);
    // 箱が無いときの左右の端は負の 0: Windows の返す 0 の符号 (左は正、右は負) と合う。
    let [left, top, right, bottom] = found.absent(Absent::Omitted, [-0.0, 0.0, -0.0, 0.0]);
    [-left, -top, right - width, bottom - height]
}

/// 置いた字 `placed` のインクの箱。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイル
/// - 後: 箱のある字ごとに、設計の箱に 大きさ / em の単位を掛けて字の位置へ置いた箱 @test(sake::guests dwover::the_default_host_matches_windows) @test(sake::guests dwsign::the_default_host_matches_windows)
pub(crate) fn glyph_boxes(files: &[FontFile], placed: &[Placement]) -> Result<Vec<InkBox>, Halt> {
    let mut boxes = Vec::with_capacity(placed.len());
    for Placement { look, size, glyph, at: [x, y] } in placed {
        let (file, face) = file_of(files, *look)?;
        let [unit, ..] = look.row.metrics;
        let scaled = |value: i16| f32::from(value) * size / f32::from(unit);
        let bounds = file.ink(face, *glyph).ok_or_else(broken)?;
        if bounds == [0; 4] {
            continue;
        }
        // 模倣は箱だけを広げるので、送りと高さは 0 にして渡す。
        let [left, low, right, high] = simulate::extent(Extent { width: 0, bounds, height: 0, top: 0 }, Simulated { simulations: look.simulations(), unit, sideways: false }).bounds;
        boxes.push(InkBox { bounds: [x + scaled(left), y - scaled(high), x + scaled(right), y - scaled(low)] });
    }
    Ok(boxes)
}

/// 行の中のオブジェクト `stood` の箱を、オブジェクトのはみ出し `over` (左・上・右・下) だけ広げたもの。
///
/// # 契約
/// - 後: 広げた長さが 0 ならオブジェクトの箱そのもの @test(tests::an_object_without_overhang_is_its_own_box)
#[must_use]
pub fn object_box(stood: &Stood, [left, top, right, bottom]: [f32; 4]) -> InkBox {
    let ([x, y], [width, height]) = (stood.corner, stood.sides);
    InkBox { bounds: [x - left, y - top, x + width + right, y + height + bottom] }
}
