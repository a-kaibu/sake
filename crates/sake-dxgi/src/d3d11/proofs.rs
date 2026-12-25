//! Direct3D 11 の数と番号の計算の検査。呼び出しとメモリの転送は除く。

use super::clear::Sheet;
use super::constants::fits;
use super::device::{Accepted, accepted, known_level};
use super::features::answer;
use super::map::allowed;
use super::raster::{scissor, viewport};
use sake_d3d11_core::resource::Usage;
use super::surface::mapping;
use super::shrink::step;
use super::states::{comparison, factor, filter};
use super::view::{Dimension, Role, part};
use super::{copy, query};

/// 箱の寸法は、辺の順が正しいときだけあり、角に足すと反対の角になる。
#[kani::proof]
#[kani::unwind(13)]
fn d3d11_boxes() {
    let corners: [u32; 6] = kani::any();
    let [left, top, front, right, bottom, back] = corners;
    match copy::region(corners) {
        Some((at, [width, height, depth])) => {
            assert!(at == [left, top, front] && width != 0 && height != 0 && depth != 0);
            assert_eq!((left.checked_add(width), top.checked_add(height), front.checked_add(depth)), (Some(right), Some(bottom), Some(back)));
        }
        None => assert!(left >= right || top >= bottom || front >= back),
    }
}

/// 受ける旗は実機の受けた五つの組だけで、拒む旗は一つだけ立っている。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_creation_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Some(Accepted::Made) => assert_eq!(flags & !0x1A9, 0),
        Some(Accepted::Refused(code)) => assert!(flags.is_power_of_two() && code & 0x8000_0000 != 0),
        None => assert!(flags & !0x1A9 != 0),
    }
}

/// 段の番号は、上の桁 9 から 11 と、下の桁の実在する組。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_levels() {
    let level: u32 = kani::any();
    let (major, minor) = (level >> 12, (level >> 8) & 0xF);
    let named = match major {
        9 => minor >= 1 && minor <= 3,
        10 | 11 => minor <= 1,
        _ => false,
    };
    assert_eq!(known_level(level), named && level & 0xFF == 0);
}

/// 答えは、大きさが答えの語の数に合うときだけある (OPTIONS2 は一語長くてもよい)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_sizes() {
    let (feature, size): (u32, u32) = kani::any();
    if let Some((words, longer)) = answer(feature, size) {
        assert!(feature < 21 && !words.is_empty());
        assert_eq!(size, (words.len() as u32 + u32::from(longer)) * 4);
        assert!(!longer || feature == 14);
    }
}

/// 写し方の番号ごとの、使い方と CPU の触り方の条件を一つずつ照合する。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_map_kinds() {
    let (usage, cpu, kind): (Usage, u32, u32) = kani::any();
    let (reads, writes) = (cpu & 0x2_0000 != 0, cpu & 0x1_0000 != 0);
    let expected = match kind {
        1 => usage == Usage::Staging && reads,
        2 => usage == Usage::Staging && writes,
        3 => usage == Usage::Staging && reads && writes,
        4 | 5 => usage == Usage::Dynamic,
        _ => false,
    };
    assert_eq!(allowed(usage, cpu, kind), expected);
}

/// 番号の次元は次元の番号の逆。
#[kani::proof]
#[kani::unwind(12)]
fn d3d11_view_dimensions() {
    let (role, number, dimension): (Role, u32, Dimension) = kani::any();
    if let Some(found) = role.dimension(number) {
        assert_eq!(role.number(found), Some(number));
    }
    if let Some(number) = role.number(dimension) {
        assert_eq!(role.dimension(number), Some(dimension));
    }
}

/// 範囲は空でなく、全体に収まる。残り全ては終わりが全体の終わり。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_view_ranges() {
    let (all, first, count): (u32, u32, u32) = kani::any();
    let end = u64::from(first) + u64::from(count);
    match part(all, first, count) {
        Some((from, many)) => {
            assert!(from == first && many != 0);
            assert!(if count == u32::MAX { u64::from(from) + u64::from(many) == u64::from(all) } else { many == count && end <= u64::from(all) });
        }
        None => assert!(count == 0 || first >= all || end > u64::from(all)),
    }
}

/// 状態の番号の範囲: D3D11_BLEND・D3D11_COMPARISON_FUNC・D3D11_FILTER の名前のある番号だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_state_enums() {
    let value: u32 = kani::any();
    let color = matches!(value, 3 | 4 | 9 | 10 | 16 | 17);
    assert_eq!(factor(value, false), value >= 1 && value <= 19 && value != 12 && value != 13);
    assert_eq!(factor(value, true), factor(value, false) && !color);
    assert_eq!(comparison(value), value.wrapping_sub(1) < 8);
    // 下から拡大縮小の段・拡大・縮小の三つの線の旗 (1・4・0x10)、非等方は 0x55、二つの桁が比べ方と減らし方。
    let (sampling, reduction) = (value & 0x7F, value >> 7);
    assert_eq!(filter(value), reduction < 4 && (sampling & !0x15 == 0 || sampling == 0x55));
}

/// 問い合わせの大きさは、あれば GetData の 4 の倍数の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_query_sizes() {
    let kind: u32 = kani::any();
    match query::size(kind) {
        Some(size) => assert!(kind < 16 && size % 4 == 0 && size >= 4 && size <= 88),
        None => assert!(kind >= 16),
    }
}

/// 受けた範囲は、寸法が負でなく、深さが 0 から 1 の昇順。
#[kani::proof]
#[kani::unwind(7)]
fn d3d11_viewports() {
    let words: [u32; 6] = kani::any();
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    match viewport(words) {
        Some(true) => assert!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite()),
        Some(false) => assert!(!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite())),
        None => assert!(left.abs() > 32_769.0 || top.abs() > 32_769.0 || width.abs() > 32_769.0 || height.abs() > 32_769.0),
    }
}

/// 受けた矩形の幅と高さは負でない。
#[kani::proof]
#[kani::unwind(5)]
fn d3d11_scissors() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let words = [left, top, right, bottom].map(i32::cast_unsigned);
    let (width, height) = (i64::from(right) - i64::from(left), i64::from(bottom) - i64::from(top));
    assert_eq!(scissor(words), width >= 0 && height >= 0);
}

/// 受けた範囲は 16 個の組に揃い、シェーダの読める数を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_constant_ranges() {
    let [first, count]: [u32; 2] = kani::any();
    let aligned = first & 0xF == 0 && count & 0xF == 0;
    assert_eq!(fits([first, count]), aligned && u64::from(count) * 16 <= 0x1_0000);
}

/// 面の旗は、下の三つの桁と、他の桁があるかだけで写し方が決まる。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_surface_maps() {
    let (usage, flags): (Usage, u32) = kani::any();
    let found = mapping(usage, flags);
    match usage {
        Usage::Default | Usage::Immutable => assert!(found.is_none()),
        Usage::Staging => assert!(found == if flags == 0 || flags & 4 != 0 { None } else { Some(flags & 3) }),
        Usage::Dynamic => assert!(found == match flags & 7 {
            0 if flags != 0 => Some(0),
            2 => Some(2),
            6 => Some(4),
            _ => None,
        }),
    }
}

/// 四角で切った面には、四角の中の画素だけが、元の位置のまま入る。
#[kani::proof]
fn d3d11_cut_sheets() {
    // 掛け算を解けるように、面の寸法は 3 ビット。四角はどの値でも。
    let size = || u32::from(kani::any::<u8>() & 7);
    let (sheet, rect) = (Sheet { start: size(), pitch: size(), height: size(), width: size() }, kani::any::<[i32; 4]>());
    let (x, y) = (size(), size());
    kani::assume(x < sheet.width && y < sheet.height);
    let [left, top, right, bottom] = rect.map(i64::from);
    let inside = (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y));
    let found = sheet.cut(4, rect);
    let place = sheet.start + y * sheet.pitch + x * 4;
    let hit = found.is_some_and(|cut| {
        let (dx, dy) = (i64::from(x) - left.max(0), i64::from(y) - top.max(0));
        assert!(cut.pitch == sheet.pitch && cut.width <= sheet.width && cut.height <= sheet.height);
        let hit = (0..i64::from(cut.width)).contains(&dx) && (0..i64::from(cut.height)).contains(&dy);
        assert!(!hit || i64::from(cut.start) + dy * i64::from(cut.pitch) + dx * 4 == i64::from(place));
        hit
    });
    assert_eq!(hit, inside);
}

/// 縮める番は、資源の番の中の、枚の最初の段でない番で、枚と段を読み戻せる。
#[kani::proof]
fn d3d11_mip_step() {
    // 掛け算と割り算を解けるように、番号は 4 ビット。
    let [all, levels, slice, level] = kani::any::<[u8; 4]>().map(|number| u32::from(number & 15));
    kani::assume(level < levels && levels <= all);
    match step(all, levels, (slice, level)) {
        Some(to) => {
            assert!(to % all != 0);
            assert_eq!((to / levels, to % levels), (slice, level));
        }
        None => assert!((slice * levels + level) % all == 0),
    }
}
