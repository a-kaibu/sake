//! 描く前の画像を作る手順: 表の色、混ぜる色、背景の下地。

use sake_gdi32_core::strip::{Grain, Place, Share, Stamp};
use sake_gdi32_core::surface::{Depth, Rgb};
use sake_geom::{Point, Size};
use sake_winapi::step::Halt;

use super::plan::Plan;
use super::share_of;
use crate::imagelist::Blend;
use crate::imagelist::ink::{Bitmap, Cmd, Edit, Script, Target};
use crate::imagelist::making::stamp;
use crate::layout::{frame, holds, inside};
use crate::pixels::{CLR_NONE, under};

/// 混ぜる色なしで色表を混ぜる色。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };

/// 描く画像のある所。
#[derive(Clone, Copy, Debug)]
pub(super) struct Picture {
    /// ビットマップ。
    pub bitmap: Bitmap,
    /// 左上。
    pub at: (i32, i32),
    /// どう用意したか。
    pub made: Made,
}

/// 描く画像の用意の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Made {
    /// 並びの帯の画像そのもの。
    Strip,
    /// 全ての画素を混ぜて、帯の空いた枠に置いた (透ける画素も黒でない。帯の外は黒)。
    Spare,
    /// 全ての画素を混ぜた、描いた後に消すビットマップ (透ける画素も黒でない)。
    Mixed,
    /// 一つおきの画素を前の色にした、描いた後に消すビットマップ。
    Speckled,
}

/// 並び `list` の混ぜた色表を、前の色 `fore` と割合 `share` で使うもの。
///
/// # 契約
/// - 拒む: 一度も混ぜていない (`blend` が `None`) 並びの前の色が CLR_NONE なら `None`
/// - 後: 前の色が覚えたもの (始めは CLR_NONE の黒) と同じなら覚えたまま、違えば新しい前の色と割合 @kani(imagelist_blend_kept) @test(sake::guests imagemix::the_default_host_matches_windows)
#[must_use]
pub const fn blend_kept(blend: Option<Blend>, fore: u32, share: Share) -> Option<Blend> {
    let known = match blend {
        Some(blend) => blend.fore,
        None => CLR_NONE,
    };
    if fore == known { blend } else { Some(Blend { fore, share }) }
}

/// 帯の大きさ `strip` の、位置 `from` から始まる大きさ `size` の矩形の、帯に入る部分の大きさ。
pub(super) fn kept(strip: (u32, u32), from: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let Size { width, height } = inside(Point { x: from.0, y: from.1 }, Size { width: size.0, height: size.1 }, Size { width: strip.0, height: strip.1 });
    (width, height)
}

/// 負でない大きさ。
pub(super) fn positive((width, height): (i32, i32)) -> Size<u32> {
    Size { width: width.max(0).cast_unsigned(), height: height.max(0).cast_unsigned() }
}

/// 16 ビットの帯の画像を、終わりの画像の次の枠で混ぜる。
///
/// 前の色があればその色と、無ければマスクのある並びは描く先の画素と、無い並びは枠に残っていた画素と、いつも半分ずつ混ぜる。画像の枠か
/// 空いた枠から始まる描く大きさの矩形が帯に入らなければ、混ぜない (前の色が無ければ、マスクのある並びは描く先を写し、無い並びは作業用の
/// ビットマップを作り直した (`fresh`) ときだけ枠を黒にする)。
fn spared(script: &mut Script, plan: &Plan<'_>, fore: u32) -> Picture {
    let Plan { list, job, size, survey, fresh } = *plan;
    let (from, _) = frame(job.index, list.size);
    let (to, _) = frame(list.count, list.size);
    let fits = [from, to].into_iter().all(|(x, y)| holds(Point { x, y }, Size { width: size.0, height: size.1 }, Size { width: survey.image.0, height: survey.image.1 }));
    let image = Bitmap::Held(list.image);
    if !fits && fore == CLR_NONE && fresh {
        script.push(Cmd::Edit { bitmap: image, area: [to.0, to.1, size.0, size.1], edit: Edit::Zero });
    }
    if fore == CLR_NONE && let Some(mask) = list.mask {
        script.push(Cmd::Tint { bitmap: image, mask: Bitmap::Held(mask), place: Place { to, size, from }, color: under(CLR_NONE) });
        script.push(Cmd::Stamp { onto: Target::Bitmap(image), source: Target::Dc(job.dc), place: Place { to, size, from: job.at }, stamp: Stamp::Copy });
    }
    if fits {
        let (other, share) = if fore == CLR_NONE { (None, Share::Half) } else { (Some(under(fore)), share_of(job.style)) };
        script.push(Cmd::Mix { bitmap: image, place: Place { to, size, from }, other, share });
    }
    Picture { bitmap: image, at: to, made: Made::Spare }
}

/// 色表のある帯の画像を、色表を混ぜて新しいビットマップに描く。帯の中の画素は、覚えた前の色 (CLR_NONE は白) と割合で混ぜた色、
/// 一度も混ぜていない色表と帯の外は黒。
fn tabled(script: &mut Script, plan: &Plan<'_>, blend: Option<Blend>) -> Picture {
    let Plan { list, job, size, survey, .. } = *plan;
    let (from, _) = frame(job.index, list.size);
    let bitmap = script.make(Grain::Screen, positive(size));
    if let Some(Blend { fore, share }) = blend {
        let part = Place { to: (0, 0), size: kept(survey.image, from, size), from };
        let color = if fore == CLR_NONE { WHITE } else { under(fore) };
        stamp(script, bitmap, Bitmap::Held(list.image), part, Stamp::Copy);
        script.push(Cmd::Mix { bitmap, place: Place { from: (0, 0), ..part }, other: Some(color), share });
    }
    Picture { bitmap, at: (0, 0), made: Made::Mixed }
}

/// 画像を前の色 `fore` (CLR_NONE なら無し) と混ぜた画像を作る。覚える色表があれば、それも返す。
pub(super) fn blended(script: &mut Script, plan: &Plan<'_>, fore: u32) -> Result<(Picture, Option<Blend>), Halt> {
    let Plan { list, job, size, .. } = *plan;
    match list.grain {
        Grain::Section(Depth::Rgb555) => return Ok((spared(script, plan, fore), None)),
        Grain::Section(Depth::Indexed4 | Depth::Indexed8) => {
            let blend = blend_kept(list.blend, fore, share_of(job.style));
            return Ok((tabled(script, plan, blend), blend));
        }
        Grain::Section(Depth::Indexed1 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32) | Grain::Screen | Grain::Mono => {}
    }
    let (from, _) = frame(job.index, list.size);
    // 前の色が無ければ、並びの背景の色 (無ければ黒) を置く。
    let color = under(if fore == CLR_NONE { list.background } else { fore });
    let into = script.make(list.grain, positive(size));
    let area = [from.0, from.1, size.0, size.1];
    script.push(Cmd::Speckle { into, image: Bitmap::Held(list.image), mask: list.mask.map(Bitmap::Held), area, color });
    Ok((Picture { bitmap: into, at: (0, 0), made: Made::Speckled }, None))
}
