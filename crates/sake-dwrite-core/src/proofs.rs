//! 文字の分割と行分けの、値を全て調べる証明。

use super::breaks::{Class, joined, mandatory, unit};
use super::compositions::{Pair, made_of};
use super::levels::is_backward;
use super::measure::{Asked, Sizing, design_metrics, nearest, recommended, rounded};
use super::real;
use super::scripts::{Script, parted};
use super::shelf::{Place, Shelf, Word};
use super::snap::Grid;
use super::spans::{Extent as Covered, Requested};
use super::wrap::{Cluster, Role, Wrapping, cluster_flags, wrapping_of};
use sake_font::design::Extent;

/// 任意の行分割の分類。
fn any_class() -> Class {
    match kani::any::<u8>() {
        0 => Class::Al,
        1 => Class::B2,
        2 => Class::Ba,
        3 => Class::Bb,
        4 => Class::Bk,
        5 => Class::Cb,
        6 => Class::Cl,
        7 => Class::Cm,
        8 => Class::Cp,
        9 => Class::Cr,
        10 => Class::Ex,
        11 => Class::Gl,
        12 => Class::Hy,
        13 => Class::Id,
        14 => Class::In,
        15 => Class::Is,
        16 => Class::Jl,
        17 => Class::Jt,
        18 => Class::Jv,
        19 => Class::Lf,
        20 => Class::Nl,
        21 => Class::Ns,
        22 => Class::Nu,
        23 => Class::Op,
        24 => Class::Po,
        25 => Class::Pr,
        26 => Class::Qu,
        27 => Class::Ri,
        28 => Class::Sp,
        29 => Class::Sy,
        30 => Class::Wj,
        _ => Class::Zw,
    }
}

/// 任意の分類は、改行の四つだけが必ず折り返し、結合しない分類は付かず、結合する文字は改行・空白・ZW の他の基底に付く。
#[kani::proof]
#[kani::unwind(2)]
fn dwrite_break_mandatory() {
    let (own, before) = (any_class(), any_class());
    assert_eq!(mandatory(own), own == Class::Bk || own == Class::Cr || own == Class::Lf || own == Class::Nl);
    let base = unit(before, None);
    assert!(!base.attached && base.class != Class::Cm);
    let next = unit(own, Some(base));
    let attached = own == Class::Cm && !mandatory(base.class) && base.class != Class::Sp && base.class != Class::Zw;
    assert_eq!(next.attached, attached);
    assert_eq!(next.class, if attached { base.class } else { unit(own, None).class });
    let around: Option<Class> = if kani::any() { Some(any_class()) } else { None };
    assert!(joined(own, Class::Wj, around) && joined(Class::Gl, own, around) && joined(own, Class::Cl, around));
    assert!(!joined(Class::Id, Class::Id, Some(Class::Id)) && !joined(Class::Ba, Class::Al, Some(Class::Ba)));
}

/// 任意のまとまりと、その役目の番号。
pub fn any_cluster() -> (usize, Cluster) {
    let roles = [Role::Plain, Role::SoftHyphen, Role::Space, Role::Tab, Role::Return, Role::Newline];
    let index: usize = kani::any();
    kani::assume(index < roles.len());
    (index, Cluster { width: kani::any(), length: kani::any(), role: roles[index], wraps: kani::any(), forced: kani::any() })
}

/// 空白の印は四つの役目だけ。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_line_roles() {
    let (index, cluster) = any_cluster();
    assert_eq!(cluster.is_white(), index >= 2);
}

/// 合成の表の引き方: 字と記号の順の組の中の、同じ組の合成した字だけを返す。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_compositions() {
    let rows: [(u16, u16, u16); 3] = kani::any();
    kani::assume((rows[0].0, rows[0].1) < (rows[1].0, rows[1].1) && (rows[1].0, rows[1].1) < (rows[2].0, rows[2].1));
    let bytes = rows.map(|(base, mark, made)| {
        let ([a, b], [c, d], [e, f]) = (base.to_le_bytes(), mark.to_le_bytes(), made.to_le_bytes());
        [a, b, c, d, e, f]
    });
    let (base, mark): (u32, u32) = (kani::any(), kani::any());
    let held = rows.iter().find(|row| u32::from(row.0) == base && u32::from(row.1) == mark);
    assert_eq!(made_of(&bytes, Pair { base, mark }), held.map(|row| u32::from(row.2)));
}

/// 用字系の並びは、決まった用字系が違うときだけ分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_scripts_part() {
    let (run, own): (Option<u32>, Option<u32>) = (kani::any(), kani::any());
    assert_eq!(parted(run.map(Script), own.map(Script)), run.is_some() && own.is_some() && run != own);
}

/// まとまりの語は、長さと印を別のビットに持つ。改行とハイフンは同時に付かず、改行は空白でもある。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_cluster_flags() {
    let (index, cluster) = any_cluster();
    let turned: bool = kani::any();
    let words = cluster_flags(cluster, turned);
    assert_eq!(words & 0xFFFF, u32::from(cluster.length));
    assert_eq!(words >> 16 & 1 == 1, cluster.wraps);
    assert_eq!(words >> 17 & 1 == 1, cluster.is_white());
    assert_eq!(words >> 18 & 1 == 1, index == 5 || cluster.forced);
    assert_eq!(words >> 19 & 1 == 1, index == 1);
    assert_eq!(words >> 20, u32::from(turned));
}

/// 切り詰めると、単語の中で折り返す方法は選ばれない。切り詰めは他の方法を変えない。右から読む文字に ASCII と漢字とかなは入らない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_layout_wrapping() {
    let value: u32 = kani::any();
    kani::assume(value < 5);
    assert_eq!(wrapping_of(value, true) == Wrapping::Word, value == 2);
    assert_eq!(wrapping_of(value, false) == Wrapping::Never, value == 1);
    assert!(value == 0 || wrapping_of(value, true) == wrapping_of(value, false));
    let point: u32 = kani::any();
    if is_backward(point) {
        assert!(point >= 0x590 && !(0x3000..0xFB00).contains(&point) && point < 0x2_0000);
    }
}

/// 語の並びで比べる範囲は、単精度の比較と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_float_ranges() {
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    assert_eq!(real::positive(bits), value > 0.0);
    assert_eq!(real::not_negative(bits), value >= 0.0);
    assert_eq!(real::gamma(bits), value > 0.0 && value <= 256.0);
    assert_eq!(real::portion(bits), value >= 0.0 && value <= 1.0);
    assert_eq!(real::number(bits), !value.is_nan());
}

/// 正の値の 4 倍は単精度の掛け算と同じ語。
#[kani::proof]
#[kani::unwind(3)]
fn dwrite_four_times() {
    let bits: u32 = kani::any();
    kani::assume(real::positive(bits));
    assert_eq!(real::four_times(bits), (f32::from_bits(bits) * 4.0).to_bits());
}

/// 版 1、二つの行の gasp の表: 8 画素まで 2、残りは 10 (縦も滑らか)。
const GASP: [u8; 12] = [0, 1, 0, 2, 0, 8, 0, 2, 0xFF, 0xFF, 0, 10];

/// 設計の寸法は、送りから箱と余白を引いた残りで、余白と箱の和が送りに戻る。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_design_metrics() {
    let extent = Extent { bounds: kani::any(), width: kani::any(), height: kani::any(), top: kani::any() };
    let [left, low, right, high] = extent.bounds.map(i32::from);
    let [lead, width, trail, top, height, below, origin] = design_metrics(extent);
    assert_eq!((lead, width, top, height), (left, i32::from(extent.width), i32::from(extent.top), i32::from(extent.height)));
    assert_eq!(lead + (right - left) + trail, width);
    assert_eq!(top + (high - low) + below, height);
    assert_eq!(origin, top + high);
}

/// 丸めは、半分を足した単精度の和を超えない最大の整数。途中で丸めない方は、正確な和を超えない最大の整数。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_rounding() {
    let value: f32 = kani::any();
    kani::assume(value.is_finite());
    let (sum, made) = (value + 0.5, rounded(value));
    assert!(made <= sum && made == made.trunc());
    assert!(sum.abs() >= 8_388_608.0 || sum < made + 1.0);
    let (exact, near) = (f64::from(value) + 0.5, f64::from(nearest(value)));
    assert!(sum.abs() >= 8_388_608.0 || near <= exact && exact < near + 1.0);
}

/// 勧める方法は、設定、100 画素以上の輪郭、GDI の測り方の順に決まる。画素は、分かれ目の両側と、数でない値。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_recommended_modes() {
    let (chosen, measuring): (u32, u32) = (kani::any(), kani::any());
    for pixels in [f32::NAN, 0.0, 99.999_99, 100.0, f32::INFINITY] {
        let expected = if chosen != 0 {
            Some(chosen)
        } else if pixels >= 100.0 {
            Some(6)
        } else {
            match measuring {
                0 => Some(if pixels > 99.0 { 5 } else { 4 }),
                1 => Some(2),
                2 => Some(3),
                _ => None,
            }
        };
        assert_eq!(recommended(Asked { chosen, measuring }, Sizing { em: pixels.to_bits(), ratio: 1.0f32.to_bits() }, &GASP), expected);
    }
}

/// 設定も GDI の測り方も無ければ、100 画素より小さいどの画素でも、丸めた画素の gasp の印が決める。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_natural_modes() {
    let pixels: f32 = kani::any();
    kani::assume(pixels > 0.0 && pixels < 100.0);
    assert_eq!(recommended(Asked { chosen: 0, measuring: 0 }, Sizing { em: pixels.to_bits(), ratio: 1.0f32.to_bits() }, &GASP), Some(if pixels >= 8.5 { 5 } else { 4 }));
}

/// 任意の形。
/// 画素に揃える軸は、行の向きが軸に沿う変換だけにあり、下の向きの倍率は 0 でない。
#[kani::proof]
fn dwrite_draw_axis() {
    let matrix: [f32; 6] = kani::any();
    let [across, up, along, down, right, below] = matrix;
    let grid = Grid { pixels: kani::any(), matrix: matrix.map(f32::to_bits) };
    let level = up == 0.0 && down != 0.0;
    let upright = across == 0.0 && along != 0.0;
    match grid.axis() {
        Some((scale, shift)) => {
            assert!(scale != 0.0 && (level || upright));
            let (known, own) = if level { (down, below) } else { (along, right) };
            assert!(scale.to_bits() == known.to_bits() && shift.to_bits() == own.to_bits());
        }
        None => assert!(!level && !upright),
    }
}

/// 範囲は、和が 32 ビットに収まるときだけ受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_layout_extents() {
    let (first, length): (u32, u32) = (kani::any(), kani::any());
    let sum = u64::from(first) + u64::from(length);
    assert_eq!(Covered::new(Requested { first, length }).is_some(), sum <= u64::from(u32::MAX));
}

/// 二つの範囲の重なる所は、任意の位置について、両方に入るときだけその位置を含む。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_layout_spans() {
    let (first, length, position): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (begin, end): (u32, u32) = (kani::any(), kani::any());
    let Some(extent) = Covered::new(Requested { first, length }) else { return };
    let both = first <= position && position < first + length && begin <= position && position < end;
    match extent.shared(begin..end) {
        Some((from, to)) => assert_eq!(both, from <= position && position < to),
        None => assert!(!both),
    }
}

/// 区画に置いた単位の並びは 4 バイトの境から始まり、次の語の並びと重ならず、位置は番地になってもその差を保つ。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_draw_shelf() {
    let units: [u16; 3] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= units.len());
    let mut shelf = Shelf::default();
    let base: u32 = kani::any();
    let first = shelf.put(&[Word::Value(kani::any())]);
    let words = shelf.put_units(&units[..count]);
    let next = shelf.size();
    let at = |place: Option<Place>| place.map(|place| place.based(base).wrapping_sub(base));
    assert_eq!((at(first), at(words)), (Some(0), Some(4)));
    assert!(next.is_some_and(|next| next % 4 == 0 && next as usize >= 4 + 2 * count && next as usize <= 4 + 2 * count + 2));
}
