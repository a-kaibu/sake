//! 文字の分割と行分けの、値を全て調べる証明。

use crate::rendering::{Modes, Params, Shown};
use sake_winapi::step::Answer;
use super::breaks::{Class, joined, mandatory, unit};
use super::compositions::{Pair, made_of};
use super::levels::is_backward;
use super::matching::{BOLD, Judged, OBLIQUE, Shape, apart, dot, preferred};
use super::measure::{Asked, Sizing, design_metrics, nearest, recommended, rounded};
use super::real;
use super::scripts::{Script, parted};
use super::shelf::{Place, Shelf, Word};
use super::snap::Grid;
use super::sorting::{inserted, split};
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
fn any_shape() -> Shape {
    Shape { weight: kani::any(), stretch: kani::any(), style: kani::any() }
}

/// 書体の表にありうる形: 太さは 1 から 999、幅は 1 から 9、傾きは 0 から 2。
fn listed_shape() -> Shape {
    let shape = any_shape();
    kani::assume((1..1000).contains(&shape.weight) && (1..10).contains(&shape.stretch) && (0..3).contains(&shape.style));
    shape
}

/// 矢は重み付きの差を 32 ビットに折り返したもので、差は成分ごと、内積は基底との積が成分になり、小さい矢では数学の内積と同じ。
#[kani::proof]
#[kani::unwind(13)]
fn dwrite_match_arrows() {
    let shape = any_shape();
    let wrapped = |value: i64| i32::from_le_bytes(value.to_le_bytes()[..4].try_into().unwrap());
    let arrow = shape.arrow();
    assert_eq!(arrow, [wrapped((i64::from(shape.stretch) - 5) * 1100), wrapped(i64::from(shape.style) * 700), wrapped((i64::from(shape.weight) - 400) * 5)]);
    let other: [i32; 3] = kani::any();
    let between = apart(arrow, other);
    for at in 0..3 {
        assert_eq!(between[at], wrapped(i64::from(arrow[at]) - i64::from(other[at])));
        let mut base = [0; 3];
        base[at] = 1;
        assert_eq!((dot(other, base), dot(base, other)), (other[at], other[at]));
    }
    let (left, right): ([i8; 3], [i8; 3]) = (kani::any(), kani::any());
    kani::assume(left.iter().chain(&right).all(|part| (-8..8).contains(part)));
    let expected = (0..3).map(|at| i32::from(left[at]) * i32::from(right[at])).sum::<i32>();
    assert_eq!(dot(left.map(i32::from), right.map(i32::from)), expected);
}

/// 模倣は、太さ 550 以下の書体に 550 を超えて 100 より遠い太さを頼まれたときの太字と、立った書体に傾きを頼まれたときの斜体だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_match_simulations() {
    let (shape, wanted) = (listed_shape(), any_shape());
    let made = shape.drawn(wanted);
    let bold = wanted.weight > 550 && shape.weight <= 550 && i64::from(wanted.weight) - i64::from(shape.weight) > 100;
    let oblique = wanted.style != 0 && shape.style == 0;
    assert_eq!(made.simulations, if bold { BOLD } else { 0 } + if oblique { OBLIQUE } else { 0 });
    assert_eq!(made.shape, Shape { weight: if bold { 700 } else { shape.weight }, stretch: shape.stretch, style: if oblique { 1 } else { shape.style } });
    assert_eq!(shape.simulated(made.simulations), made.shape);
}

/// 任意の合い方の二つの書体は、互いに合うことも、自分より合うことも無く、形か模倣が違えば片方が合い、本物の太字は同じ幅と傾きの模倣の太字に勝つ。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_match_order() {
    let wanted = any_shape();
    let judged = || Judged { gap: kani::any(), toward: kani::any() };
    let a = (listed_shape().drawn(wanted), judged());
    let b = (listed_shape().drawn(wanted), judged());
    assert!(!preferred(a, a));
    assert!(!(preferred(a, b) && preferred(b, a)));
    let (left, right) = (a.0, b.0);
    if left != right {
        assert!(preferred(a, b) || preferred(b, a));
    }
    let alike = (left.shape.stretch, left.shape.style) == (right.shape.stretch, right.shape.style);
    if alike && left.simulations & BOLD == 0 && left.shape.weight > 550 && right.simulations & BOLD != 0 {
        assert!(preferred(a, b));
    }
}

/// 値と、初めの番号を持つ要素。値だけで比べる。
type Marked = (u8, u8);

/// `items` が、番号を付けた値 `values` の並べ替えか。
fn shuffled(items: &[Marked], values: &[u8]) -> bool {
    let mark: usize = kani::any();
    kani::assume(mark < values.len());
    let mut found = 0;
    for (value, known) in items {
        if usize::from(*known) == mark {
            assert_eq!(*value, values[mark]);
            found += 1;
        }
    }
    found == 1
}

/// 四つの要素を差し込んだ並びは、同じ要素の並べ替えで、小さい順で、同じ値は初めの順。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_match_sort() {
    let values: [u8; 4] = kani::any();
    kani::assume(values.iter().all(|value| *value < 4));
    let mut items: [Marked; 4] = [(values[0], 0), (values[1], 1), (values[2], 2), (values[3], 3)];
    inserted(&mut items, &|(a, _): Marked, (b, _): Marked| a < b);
    assert!(shuffled(&items, &values));
    for pair in items.windows(2) {
        assert!(pair[0] < pair[1]);
    }
}

/// 五つの要素を分けた並びは、同じ要素の並べ替えで、範囲の前は軸より小さく、中は同じで、後は大きい。
#[kani::proof]
#[kani::unwind(7)]
fn dwrite_match_split() {
    let values: [u8; 5] = kani::any();
    kani::assume(values.iter().all(|value| *value < 5));
    let mut items: [Marked; 5] = [(values[0], 0), (values[1], 1), (values[2], 2), (values[3], 3), (values[4], 4)];
    let same = split(&mut items, &|(a, _): Marked, (b, _): Marked| a < b);
    assert!(shuffled(&items, &values));
    assert!(same.start < same.end && same.end <= items.len());
    let (pivot, _) = items[same.start];
    for (at, (value, _)) in items.iter().enumerate() {
        assert!(if at < same.start { *value < pivot } else if at < same.end { *value == pivot } else { *value > pivot });
    }
}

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

/// 任意の描画の設定の値。
fn any_params() -> Params {
    Params { gamma: kani::any(), contrast: kani::any(), gray: kani::any(), level: kani::any(), geometry: kani::any(), mode: kani::any(), fit: kani::any() }
}

/// 小数の三つの範囲と番号の範囲を全て満たす組だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_ranges() {
    let params = any_params();
    let real = |bits: u32| f32::from_bits(bits);
    let shared = real(params.gamma) > 0.0
        && real(params.gamma) <= 256.0
        && real(params.contrast) >= 0.0
        && real(params.gray) >= 0.0
        && real(params.level) >= 0.0
        && params.geometry < 3
        && params.fit < 3;
    assert_eq!(params.accepted(Modes::Old), shared && params.mode < 7);
    assert_eq!(params.accepted(Modes::New), shared && params.mode < 8);
    if params.accepted(Modes::New) {
        assert!(params.old_mode() < 7);
        assert!(params.old_mode() == params.mode || (params.mode, params.old_mode()) == (7, 5));
    }
}

/// 描画の設定の読む方法は、小数なら同じ語を ST(0) で、番号なら EAX で返す。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_answers() {
    let params = any_params();
    single(params.shown(Shown::Gamma), params.gamma);
    single(params.shown(Shown::Contrast), params.contrast);
    single(params.shown(Shown::Gray), params.gray);
    single(params.shown(Shown::Level), params.level);
    number(params.shown(Shown::Geometry), params.geometry);
    number(params.shown(Shown::Mode), params.mode);
    number(params.shown(Shown::OldMode), if params.mode == 7 { 5 } else { params.mode });
    number(params.shown(Shown::Fit), params.fit);
}

/// ST(0) の答え。
fn single(answer: Answer, bits: u32) {
    assert!(answer.single && answer.value == bits);
}

/// EAX の答え。
fn number(answer: Answer, number: u32) {
    assert!(!answer.single && answer.value == number);
}
