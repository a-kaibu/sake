//! 規則を Windows 実機の格子 (guest/gdipmat.golden) の全ての行と照らす。

use sake_ordered::{BTreeMap, BTreeSet};

use super::{Arithmetic, Carried, Change, Matrix, Mover, Order};
use crate::Point;
use sake_vector::real::{Lowered, Real, Single as _};

/// x86 の格子と、回転の行の無い x64 の格子。
const GRIDS: [(&str, Arithmetic); 2] = [
    (include_str!("../../../../guest/gdipmat.golden"), Arithmetic::Nearest),
    (include_str!("../../../../guest/x64gdipmath.golden"), Arithmetic::Lowered),
];

/// ゲストの REAL_POINTS。
const REAL_POINTS: [u32; 16] = [
    0, 0, 0x3f80_0000, 0, 0, 0x3f80_0000, 0x4049_0fdb, 0xc02d_f854, 0x461c_4000, 0xc61c_4000, 0x3dcc_cccd, 0x3e4c_cccd, 0x4b80_0001, 0x4b7f_ffff, 0x7e96_7699, 0x8000_0000,
];
/// ゲストの INT_POINTS。
const INT_POINTS: [i32; 16] = [0, 0, 1, 0, 0, 1, 7, -3, 10000, -10000, 16_777_217, -16_777_217, i32::MAX, i32::MIN, -1, 3];
/// ゲストの two の PAIRS。
const PAIRS: [[u32; 2]; 4] = [[0x4060_0000, 0xbf00_0000], [0x3dcc_cccd, 0x42f6_e979], [0, 0], [0xbf80_0000, 0x3eaa_aaab]];
/// ゲストの turned の ANGLES。
const ANGLES: [u32; 5] = [0x41f0_0000, 0x42b4_0000, 0xc234_0000, 0, 0x42f6_e979];

/// 状態の番号 (GDI+ の Ok と InvalidParameter)。
const OK: u32 = 0;
const INVALID_PARAMETER: u32 = 2;

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

/// 行の `=` の後と同じ形の、状態と語の並び。
fn row(status: u32, words: impl IntoIterator<Item = u32>) -> String {
    let mut text = status.to_string();
    for word in words {
        text.push_str(&format!(" {word:08x}"));
    }
    text
}

fn elements(matrix: &Matrix) -> [u32; 6] {
    matrix.elements().map(Real::bits)
}

/// 作れれば行列、作れなければ OutOfMemory と NULL の行。
fn made(matrix: Option<Matrix>) -> String {
    matrix.map_or_else(|| "3 null".to_owned(), |matrix| row(OK, elements(&matrix)))
}

fn points_of(values: [Real; 6]) -> [Point; 3] {
    let [a, b, c, d, e, f] = values;
    [Point { x: a, y: b }, Point { x: c, y: d }, Point { x: e, y: f }]
}

fn moved(matrix: &Matrix, transform: Mover) -> String {
    row(OK, REAL_POINTS.as_chunks::<2>().0.iter().flat_map(|[x, y]| {
        let Point { x, y } = transform(matrix, Point { x: Real::from_bits(*x), y: Real::from_bits(*y) });
        [x.bits(), y.bits()]
    }))
}

fn moved_whole(matrix: &Matrix, arithmetic: Arithmetic, carried: Carried) -> String {
    row(OK, INT_POINTS.as_chunks::<2>().0.iter().flat_map(|[x, y]| {
        let Point { x, y } = arithmetic.mover(carried)(matrix, Point { x: arithmetic.whole(*x), y: arithmetic.whole(*y) });
        [arithmetic.to_int(x), arithmetic.to_int(y)]
    }))
}

/// `m<番号> <名前>=<組か相手> ...` の行の、順の番号・組の番号から決まる行列。
fn turned(matrix: &Matrix, arithmetic: Arithmetic, name: &str, order: Order, at: usize) -> Matrix {
    if name == "rotate" {
        return matrix.rotated(Real::from_bits(ANGLES[at]), order);
    }
    let [x, y] = PAIRS[at].map(Real::from_bits);
    let change = match name {
        "translate" => Change::Translate(x, y, order),
        "scale" => Change::Scale(x, y, order),
        "shear" => Change::Shear(x, y, order),
        _ => panic!("知らない関数 {name}"),
    };
    arithmetic.changed(matrix, change).unwrap()
}

/// 恒等から要素 `element` を 2^-shift だけずらした行列 (ゲストの near_identity と同じ)。
fn near(element: usize, negative: bool, shift: u32) -> Matrix {
    let power = |shift: u32| Real::from_bits(127u32.saturating_sub(shift).unbounded_shl(23));
    let mut now = Matrix::IDENTITY.elements();
    // 1 の近くの最も小さい差は、上が 2^-23、下が 2^-24。
    let step = match (element, negative) {
        (0 | 3, false) => power(shift.min(23)),
        (0 | 3, true) => power(shift.min(24)),
        _ => power(shift),
    };
    now[element] = if negative { now[element] - step } else { now[element] + step };
    Matrix::of(now)
}

/// 行の名前と規則の答え。規則が決めない行 (引数の確かめと番号) は `None`。
fn answer(matrices: &BTreeMap<usize, Matrix>, arithmetic: Arithmetic, key: &str, value: &str) -> Option<(String, String)> {
    let (name, rest) = key.split_once(' ')?;
    if let Some(index) = name.strip_prefix('m').and_then(|index| index.parse::<usize>().ok()) {
        let matrix = matrices.get(&index).copied().unwrap();
        let head = value.split(' ').next().unwrap();
        let text = match rest {
            "elements" => row(OK, elements(&matrix))[1..].to_owned(),
            "invertible" => row(OK, [u32::from(arithmetic.changed(&matrix, Change::Invert).is_some())]),
            "identity" => row(OK, [u32::from(arithmetic.is_identity(&matrix))]),
            "invert" => arithmetic.changed(&matrix, Change::Invert).map_or_else(|| row(INVALID_PARAMETER, elements(&matrix)), |inverse| row(OK, elements(&inverse))),
            "points" => moved(&matrix, arithmetic.mover(Carried::Points)),
            "vectors" => moved(&matrix, arithmetic.mover(Carried::Vectors)),
            "points_i" => moved_whole(&matrix, arithmetic, Carried::Points),
            "vectors_i" => moved_whole(&matrix, arithmetic, Carried::Vectors),
            "equal" => matrices.iter().map(|(other, by)| if *other == index || matrix.equals(by) { '1' } else { '0' }).collect(),
            "prepend" | "append" => {
                let order = if rest == "prepend" { Order::Prepend } else { Order::Append };
                let by = *matrices.get(&head.parse().unwrap()).unwrap();
                format!("{head} {}", row(OK, elements(&arithmetic.changed(&matrix, Change::Multiply(by, order)).unwrap())))
            }
            _ => {
                let (order, at) = head.split_once('.').unwrap();
                format!("{head} {}", row(OK, elements(&turned(&matrix, arithmetic, rest, Order::of(order.parse().unwrap()).unwrap(), at.parse().unwrap()))))
            }
        };
        return Some((rest.to_owned(), text));
    }
    let text = match name {
        "angle" => row(OK, elements(&Matrix::IDENTITY.rotated(Real::from_bits(hex(rest)), Order::Prepend))),
        "near" => (8..30)
            .map(|shift| {
                let matrix = near(rest[..1].parse().unwrap(), rest.ends_with('-'), shift);
                match (arithmetic.is_identity(&matrix), matrix.equals(&Matrix::IDENTITY)) {
                    (true, true) => '3',
                    (true, false) => '1',
                    (false, true) => '2',
                    (false, false) => '0',
                }
            })
            .collect(),
        "round" => {
            let by = Real::from_bits(hex(rest));
            let matrix = arithmetic.changed(&Matrix::IDENTITY, Change::Translate(by, by, Order::Append)).unwrap();
            // ゲストの rounding は、始めの 49 行 (|by| ≤ 3) で (0, 1)、残りで (1, 1) を動かす。
            let left = i32::from(!by.abs().below(Real::from_int(4)));
            let Point { x, y } = arithmetic.mover(Carried::Points)(&matrix, Point { x: Real::from_int(left), y: Real::from_int(1) });
            row(OK, [arithmetic.to_int(x), arithmetic.to_int(y)])
        }
        "rect" | "small" | "rect_i" => {
            let words: Vec<u32> = rest.replace(" to", "").split(' ').map(hex).collect();
            let real = |word: u32| if name == "rect_i" { arithmetic.whole(word.cast_signed()) } else { Real::from_bits(word) };
            let (rect, places) = words.split_at(4);
            let (rect, places): ([u32; 4], [u32; 6]) = (rect.try_into().unwrap(), places.try_into().unwrap());
            made(arithmetic.onto(rect.map(real), points_of(places.map(real))))
        }
        _ => return None,
    };
    Some((name.to_owned(), text))
}

#[test]
fn the_rules_match_the_windows_grid() {
    let all = [
        "angle", "append", "elements", "equal", "identity", "invert", "invertible", "near", "points", "points_i", "prepend", "rect", "rect_i", "rotate", "round", "scale", "shear", "small", "translate", "vectors", "vectors_i",
    ];
    for (golden, arithmetic) in GRIDS {
        let rows: Vec<(&str, &str)> = golden.split("\r\n").filter_map(|line| line.split_once('=')).collect();
        let mut matrices = BTreeMap::new();
        for (key, value) in &rows {
            if let Some(index) = key.strip_suffix(" elements") {
                let words: Vec<Real> = value.split_whitespace().map(|word| Real::from_bits(hex(word))).collect();
                matrices.insert(index[1..].parse::<usize>().unwrap(), Matrix::of(words.try_into().unwrap()));
            }
        }
        assert_eq!(matrices.len(), 36);
        let mut seen = BTreeSet::new();
        let mut bad = Vec::new();
        for (key, value) in rows {
            let Some((name, want)) = answer(&matrices, arithmetic, key, value) else { continue };
            seen.insert(name);
            if want != value {
                bad.push(format!("{key}: Windows {value} 規則 {want}"));
            }
        }
        assert!(bad.is_empty(), "{arithmetic:?}: {} 行が違う\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
        let turns = |name: &str| arithmetic == Arithmetic::Nearest || !["angle", "rotate"].contains(&name);
        assert_eq!(seen, all.into_iter().filter(|name| turns(name)).map(str::to_owned).collect(), "格子の行の種類");
    }
}

#[test]
fn only_a_translation_is_a_shift() {
    let moved = Matrix::IDENTITY.translated(Real::from_int(3), Real::from_int(4), Order::Prepend);
    assert_eq!(moved.shift(), Some(Point { x: Real::from_int(3), y: Real::from_int(4) }));
    assert_eq!(moved.scaled(Real::from_int(2), Real::ONE, Order::Prepend).shift(), None);
}

#[test]
fn a_mirrored_rectangle_keeps_its_size_positive() {
    let mirrored = Matrix::of([-1, 0, 0, 1, 8, 8].map(Real::from_int));
    let rect = [2, 2, 4, 3].map(Real::from_int);
    assert_eq!(Matrix::placed(rect, &mirrored), Some([2, 10, 4, 3].map(Real::from_int)));
}

proptest::proptest! {
    // 丸めの向きを替えた計算は、式の一手ごとに負の無限大の方向へ丸める数 (四則は sake-vector が確かめる) で書いた式と同じ
    #[test]
    fn a_lowered_matrix_rounds_down_at_every_step(words in proptest::array::uniform8(-4096_i32..4096)) {
        let [a, b, c, d, e, f, x, y] = words.map(|word| Real::from_int(word) / Real::from_int(7));
        let matrix = Matrix::of([a, b, c, d, e, f]);
        let lowered = matrix.computed_in::<Lowered>();
        proptest::prop_assert_eq!(lowered.computed_in::<Real>(), matrix);
        let [a, b, c, d, e, f, x, y] = [a, b, c, d, e, f, x, y].map(Lowered::of);
        let pair = |point: Point| (point.x.bits(), point.y.bits());
        let real = |values: [Lowered; 6]| Matrix::of(values.map(Lowered::real));
        let point = Point { x: x.real(), y: y.real() };
        let squared = lowered.multiplied(&lowered, Order::Append).computed_in::<Real>();
        proptest::prop_assert_eq!(squared, real([a * a + b * c, a * b + b * d, c * a + d * c, c * b + d * d, e * a + f * c + e, e * b + f * d + f]));
        let sheared = lowered.sheared(x.real(), y.real(), Order::Prepend).computed_in::<Real>();
        proptest::prop_assert_eq!(sheared, real([a + y * c, b + y * d, c + x * a, d + x * b, e, f]));
        // 傾きが 1 以上なら、係数の大きさ (585 まで) に対する許容の幅より大きいので、傾きのある変換の式になる
        if !matrix.m12.abs().below(Real::ONE) {
            let moved = Arithmetic::Lowered.mover(Carried::Points)(&matrix, point);
            proptest::prop_assert_eq!(pair(moved), pair(Point { x: (x * a + y * c + e).real(), y: (x * b + y * d + f).real() }));
            let turned = lowered.vector(point);
            proptest::prop_assert_eq!(pair(turned), pair(Point { x: (x * a + y * c).real(), y: (x * b + y * d).real() }));
        }
        let determinant = a * d - b * c;
        if !lowered.is_identity() && !determinant.real().is_zero() {
            let ratio = Lowered::of(Real::ONE) / determinant;
            let inverse = lowered.inverted().map(|inverse| inverse.computed_in::<Real>());
            proptest::prop_assert_eq!(inverse, Some(real([d * ratio, -b * ratio, -c * ratio, a * ratio, (c * f - d * e) * ratio, (b * e - a * f) * ratio])));
        }
    }

    // 整数の移動と 2 の冪の倍率なら丸めが無いので、画素の座標で正しく合成できる
    #[test]
    fn opening_twice_composes_in_pixels(outer in (-64_i32..64, -64_i32..64, 0_u32..3, 0_u32..3), inner in (-64_i32..64, -64_i32..64, 0_u32..3, 0_u32..3), at in (-64_i32..64, -64_i32..64), shift in 0_u32..3) {
        let whole = |value: i32| Real::from_int(value);
        let power = |exponent: u32| whole(1_i32 << exponent);
        let made = |(dx, dy, x, y): (i32, i32, u32, u32)| Matrix::of([power(x), Real::ZERO, Real::ZERO, power(y), whole(dx), whole(dy)]);
        let (outer, inner, dots) = (made(outer), made(inner), power(shift));
        let base = outer.contained(&Matrix::IDENTITY, dots);
        let point = Point { x: whole(at.0), y: whole(at.1) };
        let in_pixels = |matrix: &Matrix, p: Point, dots: Real| {
            let moved = matrix.point(p);
            Point { x: moved.x * dots, y: moved.y * dots }
        };
        // 入れ物の中の単位は画素 (dots 1)
        let seen = in_pixels(&inner.under(&base, Real::ONE), point, Real::ONE);
        let wanted = {
            let step = inner.point(point);
            let [m11, _, _, m22, dx, dy] = outer.elements();
            Point { x: step.x * m11 + dx * dots, y: step.y * m22 + dy * dots }
        };
        proptest::prop_assert_eq!((seen.x.bits(), seen.y.bits()), (wanted.x.bits(), wanted.y.bits()));
        let nested = inner.contained(&base, Real::ONE);
        let twice = in_pixels(&Matrix::IDENTITY.under(&nested, Real::ONE), point, Real::ONE);
        proptest::prop_assert_eq!((twice.x.bits(), twice.y.bits()), (wanted.x.bits(), wanted.y.bits()));
    }

    #[test]
    fn a_mapping_sends_corners_to_corners(at in (-64_i32..64, -64_i32..64, -64_i32..64, -64_i32..64), size in (0_u32..4, 0_u32..4, 0_u32..4, 0_u32..4), shift in 0_u32..3) {
        let whole = |value: i32| Real::from_int(value);
        let power = |exponent: u32| whole(1_i32 << exponent);
        let (dst, src) = ([whole(at.0), whole(at.1), power(size.0), power(size.1)], [whole(at.2), whole(at.3), power(size.2), power(size.3)]);
        let dots = power(shift);
        let made = Matrix::<Real>::mapping(dst, src, dots).unwrap();
        for (across, down) in [(Real::ZERO, Real::ZERO), (Real::ONE, Real::ONE)] {
            let from = Point { x: (src[0] + across * src[2]) * dots, y: (src[1] + down * src[3]) * dots };
            let to = made.point(from);
            proptest::prop_assert_eq!((to.x.bits(), to.y.bits()), ((dst[0] + across * dst[2]).bits(), (dst[1] + down * dst[3]).bits()));
        }
    }
}

#[test]
fn only_an_even_scale_is_uniform() {
    let made = |x: i32, shear: i32, y: i32| Matrix::of([Real::from_int(x), Real::from_int(shear), Real::ZERO, Real::from_int(y), Real::from_int(5), Real::from_int(7)]);
    assert!(made(3, 0, 3).uniform().is_some());
    for refused in [made(2, 0, 3), made(-2, 0, -2), made(0, 0, 0), made(1, 1, 1)] {
        assert!(refused.uniform().is_none());
    }
}
