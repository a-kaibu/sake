//! グリフの輪郭の読み方。

use super::{Reader, instructions, outline, segments};

/// 一つの輪郭で四つの点のグリフ。座標の差の四つの書き方 (前と同じ・16 ビット・負の 1 バイト・正の 1 バイト) を全て使い、
/// 二つ目の点は曲線の外の制御点。命令は一つ (0x20)。
const GLYPH: [u8; 24] = [0, 1, 0, 0, 0, 0, 1, 44, 0, 10, 0, 3, 0, 1, 0x20, 0x31, 0x20, 0x27, 0x15, 1, 44, 10, 10, 10];

#[test]
fn the_packed_coordinates_are_decoded() {
    let (bbox, contours) = outline(&GLYPH).unwrap();
    assert_eq!(bbox, (0, 0, 300, 10));
    let points: Vec<Vec<(i16, i16, bool)>> = contours.iter().map(|contour| contour.iter().map(|point| (point.x, point.y, point.on)).collect()).collect();
    assert_eq!(points, [[(0, 0, true), (300, 0, false), (290, 10, true), (290, 0, true)]]);
    assert_eq!(instructions(&GLYPH), Some([0x20].as_slice()));
    // 途中で切れたグリフと複合のグリフは読まない。
    assert!((0..GLYPH.len()).all(|len| outline(GLYPH.get(..len).unwrap()).is_none()));
    assert!(outline(&[0xFF; 24]).is_none());
}

/// 形式 4 の副表一つの文字対応表。`parts` は区間ごとの (初めの字、終わりの字、グリフの番号との差)。
fn table(parts: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut words: Vec<u16> = vec![0, 1, 3, 1, 0, 12, 4, 0, 0, u16::try_from(parts.len().strict_mul(2)).unwrap(), 0, 0, 0];
    words.extend(parts.iter().map(|part| part.1));
    words.push(0);
    words.extend(parts.iter().map(|part| part.0));
    words.extend(parts.iter().map(|part| part.2));
    words.extend(parts.iter().map(|_| 0));
    words.into_iter().flat_map(u16::to_be_bytes).collect()
}

#[test]
fn the_segments_are_kept_apart() {
    // 続いた二つの区間 (0x30 と 0x31-0x33) をつながず、終わりの印の区間は数えない。
    let bytes = table(&[(0x30, 0x30, 1), (0x31, 0x33, 1), (0xFFFF, 0xFFFF, 1)]);
    assert_eq!(segments(Reader { bytes: &bytes }), Some(vec![(0x30, 1), (0x31, 3)]));
    // 0x32 のグリフが 0 番になる区間。
    let holed = table(&[(0x31, 0x33, 0u16.wrapping_sub(0x32)), (0xFFFF, 0xFFFF, 1)]);
    assert_eq!(segments(Reader { bytes: &holed }), None);
    assert_eq!(segments(Reader { bytes: &bytes[..40] }), None);
}

/// 送り幅の無い (numberOfHMetrics が 0 の) フォントは、全てのグリフを幅 0 とみなさずに断る。
#[test]
fn a_font_without_advances_is_refused() {
    let advances = |metrics: u16, hmtx: &[u8], count| {
        let mut hhea = [0; 36];
        hhea[34..].copy_from_slice(&metrics.to_be_bytes());
        super::horizontal_advances(&Reader { bytes: &hhea }, Reader { bytes: hmtx }, count)
    };
    assert_eq!(advances(2, &[1, 0, 0, 0, 2, 0, 0, 0], 4), Some(vec![0x100, 0x200, 0x200, 0x200]));
    assert_eq!(advances(3, &[1, 0, 0, 0, 2, 0, 0, 0], 2), Some(vec![0x100, 0x200]));
    assert_eq!(advances(0, &[], 0), Some(vec![]));
    assert_eq!(advances(0, &[1, 0, 0, 0], 4), None);
}

/// 複合のグリフの部品の位置・倍率・旗と、全体の命令を読むこと。点を合わせる部品と単純なグリフは断ること。
#[test]
fn the_composite_parts_keep_their_places() {
    let words = |values: &[u16]| values.iter().flat_map(|value| value.to_be_bytes()).collect::<Vec<u8>>();
    // 輪郭の数 -1、箱 (-5 0 0 0)、部品: 語の位置と丸めと USE_MY_METRICS と続きあり、バイトの位置と倍率と命令あり。
    let mut bytes = words(&[0xFFFF, 0xFFFB, 0, 0, 0, 0x0227, 7, 0xFFFF, 300, 0x010A, 9]);
    bytes.extend([0xFE, 4]);
    bytes.extend(words(&[0x2000, 2]));
    bytes.extend([0x10, 0x11]);
    let composite = super::composite(&bytes).unwrap();
    assert_eq!(composite.left, -5);
    assert_eq!(composite.parts, [
        super::Part { glyph: 7, offset: [-1, 300], scale: [0x4000, 0x4000], round: true, own_metrics: true },
        super::Part { glyph: 9, offset: [-2, 4], scale: [0x2000, 0x2000], round: false, own_metrics: false },
    ]);
    assert_eq!(composite.code, [0x10, 0x11]);
    assert_eq!(super::composite(&words(&[0xFFFF, 0, 0, 0, 0, 0x0000, 1, 0])), None);
    assert_eq!(super::composite(&words(&[1, 0, 0, 0, 0])), None);
    assert_eq!(super::composite(&bytes[..bytes.len() - 1]), None);
}
