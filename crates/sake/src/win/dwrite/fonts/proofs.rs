//! DirectWrite の書体の規則: 選ぶ順、実体の鍵、寸法、名前、表、ファイルの鍵。ゲストの読み書きとオブジェクトの表は範囲外。

use super::super::collection::{at, model_of};
use super::super::face::{known_glyph, lent_table};
use super::super::file::{file_kind, key_of, read_key};
use super::super::font::{Information, information, present};
use super::super::fonts::{BOLD, FamilyRow, FontRow, Look, OBLIQUE, Word, alike, font_of, texts};
use super::super::matching::{Judged, Shape, apart, dot, preferred};
use super::super::measure::{design_metrics, nearest, recommended, rounded};
use super::super::object::{Lent, Model};
use super::super::sorting::{inserted, split};
use crate::guest::le_bytes;
use crate::win::gdi32::text::design::Extent;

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

/// 任意の合い方の二つの書体は、互いに合うことも、自分より合うことも無く、形が違えば片方が合い、本物の太字は同じ幅と傾きの模倣の太字に勝つ。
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
    if left.shape != right.shape {
        assert!(preferred(a, b) || preferred(b, a));
    }
    let alike = (left.shape.stretch, left.shape.style) == (right.shape.stretch, right.shape.style);
    if alike && left.simulations & BOLD == 0 && left.shape.weight > 550 && right.simulations & BOLD != 0 {
        assert!(preferred(a, b));
    }
}

/// 家族の分け方の番号は、0 だけが活字の家族。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_family_models() {
    let number: u32 = kani::any();
    assert_eq!(model_of(number) == Model::Typographic, number == 0);
}

/// 情報の文字列の番号は、1 から 19 が名前表の番号、20 と 21 が meta の印で、他には無い。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_information_ids() {
    /// 番号 1 から 19 の名前表の番号。
    const NAMES: [u16; 19] = [0, 5, 7, 8, 9, 12, 10, 11, 13, 14, 1, 2, 16, 17, 19, 4, 6, 20, 21];
    let id: u32 = kani::any();
    let expected = match id {
        1..=19 => Some(Information::Name(NAMES[usize::try_from(id - 1).unwrap()])),
        20 => Some(Information::Scripts(*b"dlng")),
        21 => Some(Information::Scripts(*b"slng")),
        _ => None,
    };
    assert_eq!(information(id), expected);
}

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

/// 版 1、二つの行の gasp の表: 8 画素まで 2、残りは 10 (縦も滑らか)。
const GASP: [u8; 12] = [0, 1, 0, 2, 0, 8, 0, 2, 0xFF, 0xFF, 0, 10];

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
        assert_eq!(recommended(chosen, (pixels.to_bits(), 1.0f32.to_bits()), measuring, &GASP), expected);
    }
}

/// 設定も GDI の測り方も無ければ、100 画素より小さいどの画素でも、丸めた画素の gasp の印が決める。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_natural_modes() {
    let pixels: f32 = kani::any();
    kani::assume(pixels > 0.0 && pixels < 100.0);
    assert_eq!(recommended(0, (pixels.to_bits(), 1.0f32.to_bits()), 0, &GASP), Some(if pixels >= 8.5 { 5 } else { 4 }));
}

/// 名前と形の決まった行。`instance` が書体の番号、`simulations` が模倣。
const fn drawn_row(instance: u32, simulations: u32) -> FontRow {
    let shape = Shape { weight: 400, stretch: 5, style: 0 };
    FontRow { instance, shape, simulations, symbol: 0, metrics: [0; 10], names: &[], kind: 1, index: 0, faces: 1, glyphs: 1, path: "" }
}

/// 書体の答える番号は行の値で、太さ・幅・傾きと模倣だけが足した模倣で変わる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_look_answers() {
    let mut row = drawn_row(0, kani::any());
    row.shape = any_shape();
    (row.symbol, row.kind, row.index, row.glyphs) = (kani::any(), kani::any(), kani::any(), kani::any());
    let row: &'static FontRow = Box::leak(Box::new(row));
    let added: u32 = kani::any();
    let look = Look { row, added };
    let signed = |word| look.look_number(word).cast_signed();
    let shape = Shape { weight: signed(Word::Weight), stretch: signed(Word::Stretch), style: signed(Word::Style) };
    assert_eq!(shape, row.shape.simulated(added));
    assert_eq!(look.look_number(Word::Simulations), row.simulations | added);
    assert_eq!((look.look_number(Word::Symbol), look.look_number(Word::Kind), look.look_number(Word::Index), look.look_number(Word::Glyphs)), (row.symbol, row.kind, row.index, row.glyphs));
}

/// 模倣の行と模倣していない行を持つ家族から、どの書体の鍵でも、鍵の同じ書体を選ぶ。無い書体は選ばない。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_face_keys() {
    static ROWS: [FontRow; 4] = [drawn_row(0, 0), drawn_row(0, OBLIQUE), drawn_row(1, 0), drawn_row(2, 0)];
    static FAMILIES: [FamilyRow; 2] = [FamilyRow { names: &[], fonts: &[&ROWS[0], &ROWS[1]], real: &[&ROWS[0]] }, FamilyRow { names: &[], fonts: &[&ROWS[2]], real: &[&ROWS[2]] }];
    let at: usize = kani::any();
    kani::assume(at < ROWS.len());
    let added: u32 = kani::any();
    kani::assume(added <= BOLD | OBLIQUE && (ROWS[at].simulations == 0 || added == 0));
    let key = Look { row: &ROWS[at], added }.key();
    match font_of(&FAMILIES, key) {
        Some((family, look)) => assert!(look.key() == key && family.fonts.iter().any(|row| core::ptr::eq(*row, look.row))),
        None => assert_eq!(at, 3),
    }
}

/// 並びの番号は、中ならその要素、外なら無い。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_row_index() {
    let rows: [u8; 3] = kani::any();
    let index: u32 = kani::any();
    let expected = match index {
        0 => Some(&rows[0]),
        1 => Some(&rows[1]),
        2 => Some(&rows[2]),
        _ => None,
    };
    assert_eq!(at(&rows, index), expected);
}

/// ASCII の名前は、大文字と小文字だけの違いなら同じで、他の違いと長さの違いは別の名前。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_names_alike() {
    let bytes: [u8; 2] = kani::any();
    let given: [u8; 2] = kani::any();
    kani::assume(bytes.is_ascii() && given.is_ascii());
    let name = core::str::from_utf8(&bytes).unwrap();
    let units = given.map(u16::from);
    assert_eq!(alike(name, &units), bytes.eq_ignore_ascii_case(&given));
    assert!(!alike(name, &units[..1]));
}

/// 表の文字列の写しは、地域がそのままで、ASCII の文字列なら単位が文字の番号。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_table_texts() {
    let bytes: [u8; 2] = kani::any();
    kani::assume(bytes.is_ascii());
    let text: &'static str = Box::leak(String::from_utf8(bytes.to_vec()).unwrap().into_boxed_str());
    let copied = texts(Box::leak(Box::new([("x", text)])));
    assert_eq!(copied.len(), 1);
    assert!(copied[0].0 == "x" && copied[0].1.len() == 2);
    assert!(copied[0].1[0] == u16::from(bytes[0]) && copied[0].1[1] == u16::from(bytes[1]));
}

/// 渡した表は名前だけで見つかり、見つかるのは名前の同じ表。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_lent_tables() {
    let tables: [Lent; 3] = core::array::from_fn(|_| Lent { tag: kani::any(), base: kani::any(), size: kani::any() });
    let tag: u32 = kani::any();
    match lent_table(&tables, tag) {
        Some(found) => assert!(found.tag == tag && tables.contains(&found)),
        None => assert!(tables.iter().all(|known| known.tag != tag)),
    }
}

/// 鍵は時刻と 0 で終わる並びのときだけ読め、時刻がそのまま。
#[kani::proof]
#[kani::unwind(19)]
fn dwrite_file_keys() {
    let key: [u8; 12] = kani::any();
    let size: usize = kani::any();
    kani::assume(size <= key.len());
    let read = read_key(&key[..size]);
    let ends = size >= 10 && size % 2 == 0 && key[size - 2] == 0 && key[size - 1] == 0;
    assert_eq!(read.is_some(), ends);
    if let Some((time, path)) = read {
        assert_eq!(time.to_le_bytes(), key[..8]);
        assert_eq!(path.len() >= 17, key[8] == b'*' && key[9] == 0);
    }
}

/// 置き場所の外の道筋の鍵は、時刻と道筋に戻る。
#[kani::proof]
#[kani::unwind(19)]
fn dwrite_written_keys() {
    let time: u64 = kani::any();
    let written = key_of(time, "D:");
    assert!(read_key(&written).is_some_and(|(back, path)| back == time && path == [0x44, 0x3A]));
}

/// どの種類の実体も、集まりの実体 (2) だけが集まりのファイル (3)、他は一つの書体のファイル (2)。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_file_kinds() {
    let face: u32 = kani::any();
    assert_eq!(file_kind(face), if face == 2 { 3 } else { 2 });
}

/// 実体に在る番号はそのままで、無い番号は 0。文字は、グリフが 0 でないときだけ在る。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_known_glyphs() {
    let (glyph, glyphs): (u16, u32) = (kani::any(), kani::any());
    let known = known_glyph(glyph, glyphs);
    assert!(glyphs == 0 || u32::from(known) < glyphs);
    assert!(if u32::from(glyph) < glyphs { known == glyph } else { known == 0 });
    assert_eq!(present(glyph), u32::from(glyph != 0));
}

/// 寸法の 10 語は、順のまま、語ごとに下のバイトが先。
#[kani::proof]
#[kani::unwind(11)]
fn dwrite_design_words() {
    let metrics: [u16; 10] = kani::any();
    let bytes = le_bytes(&metrics);
    assert_eq!(bytes.len(), 20);
    let at: usize = kani::any();
    kani::assume(at < metrics.len());
    assert_eq!([bytes[2 * at], bytes[2 * at + 1]], metrics[at].to_le_bytes());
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
