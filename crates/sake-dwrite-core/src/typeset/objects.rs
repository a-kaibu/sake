//! 行の中のオブジェクトの区切り。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::{Piece, Strip, refused};
use crate::cases::DwriteCase;
use crate::grains::Grain;
use crate::layout::measured::{Measured, conditioned};
use crate::place::Rise;
use crate::shaping::{spread, units_in};
use crate::wrap::{Cluster, Role};

/// 行の中のオブジェクトの並び `strip` の、範囲全体を一つにしたまとまり。`grains` は範囲の文字のまとまり。
///
/// # 契約
/// - 拒む: 測っていないオブジェクトなら 拒む理由
/// - 後: 幅はオブジェクトの幅 (字の間隔を含む)、上がりは基線、下がりは残りの高さ。折り返せるかは範囲の終わりの文字の折り返しを後ろの条件で
///   直したもの、空白の印は範囲の全てが空白のとき @test(sake::guests dwinline::the_default_host_matches_windows)
pub(super) fn object_piece(measured: &Measured, (strip, backward): (&Strip<'_>, bool), grains: &[Grain]) -> Result<Piece, Halt> {
    let item = measured.item(strip.object).ok_or_else(|| refused(DwriteCase::Unmeasured))?;
    let [width, ..] = item.metrics.map(f32::from_bits);
    let [leading, trailing, _] = strip.style.gaps;
    let last = grains.last().ok_or_else(|| refused(DwriteCase::Unmeasured))?;
    let (wraps, forced) = conditioned(last.wraps, item.conditions.get(1).copied().absent_default(Absent::PastEnd));
    let role = if grains.iter().all(|grain| grain.role == Role::Space) { Role::Space } else { Role::Plain };
    let cluster = Cluster { width: spread(width, strip.style.gaps, backward).width, length: units_in(grains), role, wraps, forced };
    let rise = Rise::standing(item.metrics.map(f32::from_bits));
    let shift = if backward { trailing } else { leading };
    Ok(Piece { cluster, rise, size: strip.style.size, look: strip.look, shift, point: grains.first().and_then(|grain| grain.points.first()).copied().absent_default(Absent::Empty), drawn: Vec::new(), object: strip.object, paired: false, stood: strip.stood })
}

/// 前のまとまりの後ろの折り返しを、後ろのオブジェクトの前の条件で直す。
///
/// # 契約
/// - 後: オブジェクトの前のまとまりだけが [`conditioned`] の折り返しになる @test(sake::guests dwinline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut [Piece], &Measured) -> Result<(), Halt>)]
pub(super) fn preceded(pieces: &mut [Piece], measured: &Measured) -> Result<(), Halt> {
    for index in 1..pieces.len() {
        let object = pieces.get(index).map(|piece| piece.object).absent(Absent::PastEnd, 0);
        if object == 0 {
            continue;
        }
        let condition = measured.item(object).ok_or_else(|| refused(DwriteCase::Unmeasured))?.conditions.first().copied().absent_default(Absent::Empty);
        if let Some(before) = pieces.get_mut(index.wrapping_sub(1)) {
            (before.cluster.wraps, before.cluster.forced) = conditioned(before.cluster.wraps, condition);
        }
    }
    Ok(())
}
