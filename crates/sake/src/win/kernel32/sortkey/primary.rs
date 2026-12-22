//! 932 の日本語 (日本) の地域で、ASCII でない文字を含む列を並べ方のキーの主の重みで比べる。
//!
//! Windows 実機 (808 の日本語の環境で guest/sortkey932.c を動かした guest/sortkey932.txt) で測った規則:
//! - 932 の ASCII でない一文字ずつ (1 バイトの文字と全ての先頭・後のバイトの組) の LCMAP_SORTKEY の主の重み (最初の
//!   区切り 01 の前) は表 `PRIMARY_RUNS_932` の通り (長さ 0 の文字もある)。大文字と小文字を区別しても同じ。
//! - 主の重みは前後の文字で変わらず並べたものになる ("a" + 文字、文字 + "a"、"ア" + 文字 で確かめた)。ただし `CONTEXT_932`
//!   の文字 (長音の印・繰り返しの印など) は前の文字の主の重みを繰り返すので、その文字から後の主の重みは前の文字による。
//! - キーは主の重みの後に区切り 01 が来て、主の重みのバイトは 02 以上なので、主の重みの列が違えばその順がキーの順
//!   (CompareStringA・lstrcmpiA の答え) になる。主の重みの列が同じなら後の重み (区別・大文字と小文字・幅・かなの種類) で
//!   決まり、ASCII でない文字の後の重みは測っていない。

use std::cmp::Ordering;

use super::{Rules, Weight, weight};

/// 主の重みが一定の差で増える文字の並び (問う順の番号 `start` から `count` 文字)。
pub(super) struct PrimaryRun {
    /// 最初の文字の問う順の番号。
    start: u16,
    /// 文字の数。
    count: u16,
    /// 最初の文字の主の重み。
    first: &'static [u8],
    /// 次の文字の主の重みとの差 (大きい方が先の整数として)。
    step: u32,
}

include!(concat!(env!("OUT_DIR"), "/sortkey932_table.rs"));

/// 932 の ASCII でない文字の、guest/sortkey932.c が問う順の番号 (1 バイトの文字は上のバイトを 0 にした値)。
///
/// # 契約
/// - 拒む: 932 の文字でない値は `None` @kani(kernel_sort_ordinal_932)
/// - 後: 1 バイトの 0x80・0xA0-0xDF・0xFD-0xFF は 0 から 67、2 バイトはその後に先頭と後のバイトの順
///
/// 篩型で絞らない: 文字の値は u16 の全ての値をとる (932 の文字でない値は None)
#[flux_rs::sig(fn(u16) -> Option<u16>)]
pub(super) fn ordinal(code: u16) -> Option<u16> {
    let [lead, trail] = code.to_be_bytes();
    let trail_wide = u16::from(trail);
    if lead == 0 {
        return match trail {
            0x80 => Some(0),
            0xA0..=0xDF => Some(trail_wide.wrapping_sub(0x9F)),
            0xFD..=0xFF => Some(trail_wide.wrapping_sub(0xFD).wrapping_add(65)),
            _ => None,
        };
    }
    let lead_index = match lead {
        0x81..=0x9F => u16::from(lead).wrapping_sub(0x81),
        0xE0..=0xFC => u16::from(lead).wrapping_sub(0xE0).wrapping_add(31),
        _ => return None,
    };
    let trail_index = match trail {
        0x40..=0x7E => trail_wide.wrapping_sub(0x40),
        0x80..=0xFC => trail_wide.wrapping_sub(0x80).wrapping_add(63),
        _ => return None,
    };
    Some(lead_index.wrapping_mul(188).wrapping_add(trail_index).wrapping_add(68))
}

/// 先頭のバイトか。
///
/// # 契約
/// - 後: 0x81-0x9F か 0xE0-0xFC なら真 @kani(kernel_sort_ordinal_932)
///
/// 篩型で絞らない: バイトは u8 の全ての値をとる
#[flux_rs::sig(fn(u8) -> bool)]
const fn lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// 一文字の主の重みを `out` に足す。
///
/// # 契約
/// - 前: `code` は [`ordinal`] が番号を返す値
/// - 拒む: 表に無い番号なら `None` (前を破ったときだけ)
/// - 後: 表の並びの最初の重みに番号の差 × 差を足した値を、最初の重みと同じ長さで足す
/// - 変える: out
///
/// 篩型で絞らない: 文字の値は u16 の全ての値をとる
#[flux_rs::sig(fn(u16, &mut Vec<u8>) -> Option<()>)]
fn push_primary(code: u16, out: &mut Vec<u8>) -> Option<()> {
    let at = ordinal(code)?;
    let index = PRIMARY_RUNS_932.partition_point(|run| run.start <= at).checked_sub(1)?;
    let run = PRIMARY_RUNS_932.get(index)?;
    let offset = at.checked_sub(run.start)?;
    if offset >= run.count {
        return None;
    }
    if offset == 0 {
        out.extend_from_slice(run.first);
        return Some(());
    }
    let length = run.first.len();
    let base = run.first.iter().fold(0u32, |value, &byte| (value << 8) | u32::from(byte));
    let value = base.checked_add(u32::from(offset).checked_mul(run.step)?)?;
    out.extend_from_slice(value.to_be_bytes().get(4usize.checked_sub(length)?..)?);
    Some(())
}

/// 列の主の重み: 分かる先頭と、そこで切れたか (前の文字で主の重みが変わる文字から後は分からない)。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Primaries {
    /// 分かる主の重みのバイト。
    pub(super) known: Vec<u8>,
    /// 前の文字で変わる文字で切れた。
    pub(super) cut: bool,
}

/// 932 の設定の決まり `rules` での、バイトの列の主の重み。
///
/// # 契約
/// - 前: `rules` は 932 の設定 @caller
/// - 拒む: 0x00、範囲の外の後のバイトを含むか、SORT_STRINGSORT で主の重みの無い ASCII でない文字 (並ぶ所を測っていない) を含めば `None`
/// - 後: ASCII は [`weight`] の主の重み、他は guest/sortkey932.txt の表の主の重みを並べ (列の終わりの先頭のバイトは [`LONE_LEAD`](super::LONE_LEAD))、`CONTEXT_932` の文字で切る。一つだけのバイトは guest/lonebyte.ja-golden のキーの主の重み @test(the_measured_pairs_order_like_windows) @test(sake::guests lonebyte_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], Rules) -> Option<Primaries>)]
pub(super) fn primaries(text: &[u8], rules: Rules) -> Option<Primaries> {
    // 一つだけのバイトは、前の文字で変わる文字も主の重みの無い文字も、測ったキーがある。
    if let [byte] = text && let Some(key) = byte.checked_sub(0x80).and_then(|at| super::LONE_KEYS.get(usize::from(at))) {
        return Some(Primaries { known: key.iter().copied().take_while(|weight| *weight != super::SEPARATOR).collect(), cut: false });
    }
    let mut known = Vec::new();
    let mut at = 0usize;
    while let Some(&byte) = text.get(at) {
        let code = if byte < 0x80 {
            match weight(byte, rules) {
                Weight::Unmeasured => return None,
                Weight::Primary(pair) | Weight::Upper(pair) | Weight::Wide(pair) | Weight::Kana(super::Kana { primary: pair, .. }) => known.extend_from_slice(&pair),
                Weight::Special(_) => {}
            }
            at = at.wrapping_add(1);
            continue;
        } else if lead(byte) {
            let Some(&trail) = text.get(at.wrapping_add(1)) else {
                known.extend_from_slice(&super::LONE_LEAD);
                break;
            };
            at = at.wrapping_add(2);
            u16::from_be_bytes([byte, trail])
        } else {
            at = at.wrapping_add(1);
            u16::from(byte)
        };
        if CONTEXT_932.contains(&code) {
            return Some(Primaries { known, cut: true });
        }
        let before = known.len();
        push_primary(code, &mut known)?;
        if rules.string_sort && known.len() == before {
            return None;
        }
    }
    Some(Primaries { known, cut: false })
}

/// 二つの主の重みの列でキーの順が決まるならその順。
///
/// # 契約
/// - 拒む: 失敗しない (決まらない組は `None`)
/// - 後: 分かる共通の範囲で違うバイトがあればその順。切れていない方が短く、他方の分かる先頭がそれより長ければ短い方が先
///   (区切り 01 は主の重みのバイトより小さい)。他 (同じ列か、切れた所までで決まらない) は `None` @kani(kernel_sort_primary_order)
///
/// 篩型で絞らない: バイトの列はどの長さでも
#[flux_rs::sig(fn(&[u8], bool, &[u8], bool) -> Option<Ordering>)]
pub(super) fn order(first: &[u8], first_cut: bool, second: &[u8], second_cut: bool) -> Option<Ordering> {
    if let Some((a, b)) = first.iter().zip(second).find(|(a, b)| a != b) {
        return Some(a.cmp(b));
    }
    match first.len().cmp(&second.len()) {
        Ordering::Less if !first_cut => Some(Ordering::Less),
        Ordering::Greater if !second_cut => Some(Ordering::Greater),
        Ordering::Less | Ordering::Greater | Ordering::Equal => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::Rules;
    use super::{PAIR_ORDERS_932, order, primaries};
    use crate::run::CodePage;

    /// guest/sortkey932.c の組 (同じ順)。主の重みで決まる組は 808 の lstrcmpiA の答えと同じ順、決まらない組 (全角と半角の
    /// 違いだけ) は `None`。
    const PAIRS: [(&[u8], &[u8]); 6] = [
        (b"Symbol", b"\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e"),
        (b"Symbol", b"\x83\x81\x83\x43\x83\x8a\x83\x49"),
        (b"Symbol", b"\x9f\x52\x83\x53\x83\x56\x83\x62\x83\x4e"),
        (b"Symbol", b"\x82\x72\x82\x78\x82\x6c\x82\x61\x82\x6e\x82\x6b"),
        (b"\x83\x41", b"\xb1"),
        (b"Arial", b"\x82\x60rial"),
    ];

    #[test]
    fn the_measured_pairs_order_like_windows() {
        let rules = Rules { ignore_case: true, string_sort: false, code_page: CodePage::Japanese };
        let mut decided = 0;
        for ((first, second), measured) in PAIRS.iter().zip(PAIR_ORDERS_932) {
            let (Some(a), Some(b)) = (primaries(first, rules), primaries(second, rules)) else { panic!("測った組の列が読めない") };
            match order(&a.known, a.cut, &b.known, b.cut) {
                Some(got) => {
                    assert_eq!(got, measured, "{first:02x?} / {second:02x?}");
                    decided += 1;
                }
                None => assert_eq!(a.known, b.known, "主の重みが違うのに決まらない: {first:02x?} / {second:02x?}"),
            }
        }
        assert_eq!(decided, 3, "主の重みで決まる組の数");
    }
}
