//! 要素の並べ替えに使うバイトの順の表と、要素の大きさ。

use sake_cpu::ieee::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_x64::inst::sse::Lane;
use sake_cpu::inst::sse::Shuffle;
use crate::ir::vector::{Short, Tiny};

/// 8・16 ビットの欄。
pub(super) const fn tiny(lane: Lane) -> Option<Tiny> {
    match lane {
        Lane::B => Some(Tiny::B),
        Lane::W => Some(Tiny::W),
        Lane::D | Lane::Q => None,
    }
}

/// 8・16・32 ビットの欄。
pub(super) const fn short(lane: Lane) -> Option<Short> {
    match lane {
        Lane::B => Some(Short::B),
        Lane::W => Some(Short::W),
        Lane::D => Some(Short::D),
        Lane::Q => None,
    }
}

/// 倍精度なら 8、単精度なら 4。
#[flux_rs::spec(fn(Size) -> u8{v: v == 4 || v == 8})]
pub(super) const fn bytes(size: Size) -> u8 {
    match size {
        Size::Single => 4,
        Size::Double => 8,
    }
}

/// 番号 i ごとの `each(i)` を並べた、バイトの並べ替えの番号。
pub(super) fn order<F: Fn(u8) -> u8>(each: F) -> [u8; 16] {
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map(each)
}

/// 欄の並べ替え: 幅 `size` バイトの欄 i を、並べた 32 バイトの欄 `from(i)` から取る。
pub(super) fn lanes<F: Fn(u8) -> u8>(size: u8, from: F) -> [u8; 16] {
    order(|at| {
        let (lane, byte) = (at.checked_div(size).absent(Absent::DividedByZero, 0), at.checked_rem(size).absent(Absent::DividedByZero, 0));
        from(lane).wrapping_mul(size).wrapping_add(byte)
    })
}

/// 欄 `lane` のバイト数。
#[flux_rs::spec(fn(Lane) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
pub(super) const fn size(lane: Lane) -> u8 {
    match lane {
        Lane::B => 1,
        Lane::W => 2,
        Lane::D => 4,
        Lane::Q => 8,
    }
}

/// 二つの値の下の半分か上の半分の欄を、交互に並べる番号。
pub(super) fn unpack(lane: Lane, high: bool) -> [u8; 16] {
    let count = 16u8.checked_div(size(lane)).absent(Absent::DividedByZero, 1);
    let base = if high { count >> 1 } else { 0 };
    lanes(size(lane), |at| base.wrapping_add(at >> 1).wrapping_add(if at & 1 == 0 { 0 } else { count }))
}

/// SHUFPS・SHUFPD・PSHUFD・PSHUFLW・PSHUFHW の番号 (一つ目が `dst`、二つ目が `src`)。
///
/// # 契約
/// - 後: 参照実行器の並べ替えと同じ番号 @test(x64_blocks_and_their_rewrites_match_the_reference)
pub(super) fn shuffle(kind: Shuffle, imm: u8) -> [u8; 16] {
    let pick = |at: u8| imm.wrapping_shr(u32::from(at & 3).wrapping_mul(2)) & 3;
    match kind {
        Shuffle::Singles => lanes(4, |at| pick(at).wrapping_add(if at < 2 { 0 } else { 4 })),
        Shuffle::Doubles => lanes(8, |at| if at == 0 { imm & 1 } else { (imm >> 1 & 1).wrapping_add(2) }),
        Shuffle::Dwords => lanes(4, |at| pick(at).wrapping_add(4)),
        Shuffle::LowWords => lanes(2, |at| if at < 4 { pick(at).wrapping_add(8) } else { at.wrapping_add(8) }),
        Shuffle::HighWords => lanes(2, |at| if at < 4 { at.wrapping_add(8) } else { pick(at).wrapping_add(12) }),
    }
}
