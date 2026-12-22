//! SIMD のレジスタの読み書きの解読。

use super::float::vreg;
use super::memory::{indexed, moved_pair};
use super::{reg, reg_or_sp};
use crate::bits::{field, flag, signed_field, wide};
use crate::inst::{Address, Inst, Lane, Layout, Shape, VectorMemory, Writeback};
use crate::state::Span;

/// SIMD のレジスタの読み書き。
///
/// # 契約
/// - 拒む: この CPU に無いか、結果が一つに決まらない組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
    let memory = match (field(word, 27, 3), flag(word, 24)) {
        (0b001, one) => structure(word, one),
        (0b011, false) => match scaled(field(word, 30, 2)) {
            Some((size, _)) => {
                let at = Address::Literal(signed_field(word, 5, 19).wrapping_shl(2));
                Some(VectorMemory::Load { size, rt: vreg(word, 0), at })
            }
            None => None,
        },
        (0b101, _) => pair(word),
        (0b111, _) => single(word),
        _ => None,
    };
    match memory {
        Some(memory) => Some(Inst::VectorMemory(memory)),
        None => None,
    }
}

/// 組と PC からの読み出しの、大きさの番号。
///
/// # 契約
/// - 拒む: 3 は無いので `None`
/// - 後: 0 から順に 4・8・16 バイトと、その対数
///
/// 篩型で絞らない: 欄の値で、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<(Span, u32)>)]
const fn scaled(bits: u32) -> Option<(Span, u32)> {
    match bits {
        0 => Some((Span::B4, 2)),
        1 => Some((Span::B8, 3)),
        2 => Some((Span::B16, 4)),
        _ => None,
    }
}

/// 続く二つの読み書き (LDP・STP・LDNP・STNP)。
///
/// # 契約
/// - 拒む: 無い組か、同じレジスタへ二つ読む形なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<VectorMemory>)]
const fn pair(word: u32) -> Option<VectorMemory> {
    let Some((size, scale)) = scaled(field(word, 30, 2)) else { return None };
    let (rt, rt2, at) = (vreg(word, 0), vreg(word, 10), moved_pair(word, scale));
    if !flag(word, 22) {
        return Some(VectorMemory::StorePair { size, rt, rt2, at });
    }
    if field(word, 0, 5) == field(word, 10, 5) { None } else { Some(VectorMemory::LoadPair { size, rt, rt2, at }) }
}

/// 一つのレジスタの読み書き。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<VectorMemory>)]
const fn single(word: u32) -> Option<VectorMemory> {
    // 16 バイトは、大きさの番号が 0 で、ビット 23 が 1 の組だけが表す。
    let (size, scale) = match (field(word, 30, 2), flag(word, 23)) {
        (0, false) => (Span::B1, 0),
        (1, false) => (Span::B2, 1),
        (2, false) => (Span::B4, 2),
        (3, false) => (Span::B8, 3),
        (0, true) => (Span::B16, 4),
        _ => return None,
    };
    let at = match (flag(word, 24), flag(word, 21), field(word, 10, 2)) {
        // EL0 の権限で読む形は、SIMD のレジスタには無い。
        (false, false, 2) => return None,
        _ => indexed(word, scale),
    };
    let rt = vreg(word, 0);
    match at {
        Some(at) if flag(word, 22) => Some(VectorMemory::Load { size, rt, at }),
        Some(at) => Some(VectorMemory::Store { size, rt, at }),
        None => None,
    }
}

/// 構造体の読み書き (LD1 から LD4、ST1 から ST4、LD1R から LD4R)。
///
/// # 契約
/// - 拒む: 無い組か、使わない欄が埋まっていれば `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, bool) -> Option<VectorMemory>)]
const fn structure(word: u32, one: bool) -> Option<VectorMemory> {
    let (after, load) = (flag(word, 23), flag(word, 22));
    if flag(word, 31) || (!after && field(word, 16, 5) != 0) {
        return None;
    }
    let Some(layout) = (if one { one_element(word) } else { whole(word) }) else { return None };
    if matches!(layout, Layout::Replicate { .. }) && !load {
        return None;
    }
    let (rt, rn) = (vreg(word, 0), reg_or_sp(word, 5));
    let at = match (after, field(word, 16, 5)) {
        (false, _) => Address::Offset { rn, offset: 0, writeback: Writeback::None },
        // 31 番は、触れたバイト数だけ進めるという意味になる。
        (true, 31) => Address::Offset { rn, offset: wide(layout.bytes()), writeback: Writeback::After },
        (true, _) => Address::AfterIndex { rn, rm: reg(word, 16) },
    };
    Some(if load { VectorMemory::LoadStructure { layout, rt, at } } else { VectorMemory::StoreStructure { layout, rt, at } })
}

/// 要素の幅の番号 (下位 2 ビット) が表す幅と、128 ビットに入る数。
///
/// # 契約
/// - 後: 0 から順に B・H・S・D
///
/// 篩型で絞らない: 欄の値で、下位 2 ビットだけを読む
#[flux_rs::spec(fn(u32) -> (Lane, u32))]
const fn lanes(bits: u32) -> (Lane, u32) {
    match bits % 4 {
        0 => (Lane::B, 16),
        1 => (Lane::H, 8),
        2 => (Lane::S, 4),
        _ => (Lane::D, 2),
    }
}

/// レジスタ全体を読み書きする形。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す対応
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Layout>)]
const fn whole(word: u32) -> Option<Layout> {
    let full = flag(word, 30);
    let (lane, count) = lanes(field(word, 10, 2));
    let (groups, members) = match field(word, 12, 4) {
        0b0000 => (1, 4),
        0b0010 => (4, 1),
        0b0100 => (1, 3),
        0b0110 => (3, 1),
        0b0111 => (1, 1),
        0b1000 => (1, 2),
        0b1010 => (2, 1),
        _ => return None,
    };
    if flag(word, 21) || (!full && matches!(lane, Lane::D) && members != 1) {
        return None;
    }
    let count = if full { count } else { count.wrapping_shr(1) };
    Some(Layout::Whole { shape: Shape { lane, count }, groups, members })
}

/// 一つの要素を読み書きする形と、全ての要素へ写す形。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す対応
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Layout>)]
const fn one_element(word: u32) -> Option<Layout> {
    let members = field(word, 13, 1).wrapping_mul(2).wrapping_add(field(word, 21, 1)).wrapping_add(1);
    let (size, part) = (field(word, 10, 2), field(word, 12, 1));
    // 要素の番号は、Q・S・大きさの欄を上から並べた 4 ビットの、使う上のビット。
    let place = field(word, 30, 1).wrapping_mul(8).wrapping_add(part.wrapping_mul(4)).wrapping_add(size);
    let (lane, index) = match (field(word, 14, 2), size) {
        (0, _) => (Lane::B, place),
        (1, 0 | 2) => (Lane::H, place.wrapping_shr(1)),
        (2, 0) => (Lane::S, place.wrapping_shr(2)),
        (2, 1) if part == 0 => (Lane::D, place.wrapping_shr(3)),
        (3, _) if part == 0 => {
            let (lane, count) = lanes(size);
            let count = if flag(word, 30) { count } else { count.wrapping_shr(1) };
            return Some(Layout::Replicate { shape: Shape { lane, count }, members });
        }
        _ => return None,
    };
    Some(Layout::One { lane, index, members })
}
