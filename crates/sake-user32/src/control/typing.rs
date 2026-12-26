//! 一行の Edit の文字と選択の、キーとマウスの入力での変わり方の計算。状態を読まず、書き戻さない。
//!
//! Windows 実機 (guest/editline.golden) で測った範囲だけを答え、他は `None`。
//! - WM_CHAR の 0x20 から 0x7E の文字は、選択を替えて (空の選択ならそこへ入れて)、その後ろにキャレットを置く。
//! - WM_CHAR の 8 (Backspace) は、選択があれば消し、無ければ前の一文字を消す。先頭では何もしない。
//! - VK_DELETE は、空の選択の後ろの一文字を消す。終わりでは何もしない。
//! - VK_HOME・VK_END・VK_LEFT・VK_RIGHT は、空の選択のキャレットを動かす。
//! - クリックは、押した位置に最も近い文字の境目 (ちょうど中ほどなら後ろ) にキャレットを置く。

use super::edit::Selection;

/// 文字を消す WM_CHAR (Backspace)。
const BACKSPACE: u16 = 0x08;

/// 入力の後の文字と選択。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    /// 何も変わらない。
    Same,
    /// 文字を替えた。
    Changed {
        /// 新しい文字。
        units: Vec<u16>,
        /// 空の選択 (キャレット) の位置。
        caret: u32,
    },
}

/// キャレットを動かすキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    /// VK_HOME。
    Home,
    /// VK_END。
    End,
    /// VK_LEFT。
    Left,
    /// VK_RIGHT。
    Right,
}

/// 範囲 `from`..`to` の文字を `put` に替えた文字と、その後ろの位置。
fn splice(units: &[u16], from: usize, to: usize, put: Option<u16>) -> Option<Edited> {
    let mut changed: Vec<u16> = units.get(..from)?.to_vec();
    changed.extend(put);
    let caret = u32::try_from(changed.len()).ok()?;
    changed.extend_from_slice(units.get(to..)?);
    Some(Edited::Changed { units: changed, caret })
}

/// 文字 `units` (ASCII) の選択 `selection` で WM_CHAR の `unit` を受ける。
///
/// # 契約
/// - 拒む: ASCII でない文字、Backspace の他の制御文字、0x7F 以上の入力、文字の外の選択は `None`
/// - 後: モジュールの説明の文字と位置 @test(typed_characters_replace_the_selection)
///
/// 篩型で絞らない: 入力はゲストの値で u16 の全ての値をとる
pub(crate) fn character(units: &[u16], selection: Selection, unit: u16) -> Option<Edited> {
    if units.iter().any(|unit| *unit >= 0x80) {
        return None;
    }
    let (from, to) = selection.ends();
    let (from, to) = (usize::try_from(from).ok()?, usize::try_from(to).ok()?);
    if from > to || to > units.len() {
        return None;
    }
    match unit {
        BACKSPACE if from != to => splice(units, from, to, None),
        BACKSPACE => match from.checked_sub(1) {
            Some(before) => splice(units, before, to, None),
            None => Some(Edited::Same),
        },
        0x20..=0x7E => splice(units, from, to, Some(unit)),
        _ => None,
    }
}

/// 文字 `units` の選択 `selection` で VK_DELETE を受ける。
///
/// # 契約
/// - 拒む: ASCII でない文字、空でない選択、文字の外の選択は `None`
/// - 後: キャレットの後ろの一文字を消す。終わりなら変わらない @test(delete_removes_the_next_character)
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
pub(crate) fn delete(units: &[u16], selection: Selection) -> Option<Edited> {
    if units.iter().any(|unit| *unit >= 0x80) {
        return None;
    }
    let (from, to) = selection.ends();
    let at = usize::try_from(from).ok().filter(|at| from == to && *at <= units.len())?;
    match at.checked_add(1).filter(|next| *next <= units.len()) {
        Some(next) => splice(units, at, next, None),
        None => Some(Edited::Same),
    }
}

/// 長さ `len` の文字の選択 `selection` で、キャレットを動かすキー `motion` を受けた後の位置。
///
/// # 契約
/// - 拒む: 空でない選択と文字の外の位置は `None`
/// - 後: `len` 以下の位置 @test(motions_stay_inside_the_text)
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
pub(crate) const fn motion(len: u32, selection: Selection, motion: Motion) -> Option<u32> {
    let (from, to) = selection.ends();
    if from != to || from > len {
        return None;
    }
    Some(match motion {
        Motion::Home => 0,
        Motion::End => len,
        Motion::Left => from.saturating_sub(1),
        Motion::Right => {
            if from < len {
                from.saturating_add(1)
            } else {
                len
            }
        }
    })
}

/// 文字の左端から `offset` 画素の所を押したときのキャレットの位置。`ends` は始めから一文字目、二文字目、と順の終わりまでの幅。
///
/// # 契約
/// - 後: 中ほどが `offset` 以下の文字の数 @test(a_click_takes_the_nearest_boundary)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
pub(crate) fn position(offset: i64, ends: &[i64]) -> u32 {
    let mut start: i64 = 0;
    let mut passed: u32 = 0;
    for &end in ends {
        if offset.saturating_mul(2) < start.saturating_add(end) {
            break;
        }
        passed = passed.saturating_add(1);
        start = end;
    }
    passed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn chosen(from: u32, to: u32, len: u32) -> Selection {
        Selection::default().chosen(from, to, len)
    }

    fn changed(text: &str, caret: u32) -> Option<Edited> {
        Some(Edited::Changed { units: units(text), caret })
    }

    #[test]
    fn typed_characters_replace_the_selection() {
        let text = units("cab");
        assert_eq!(character(&text, chosen(1, 1, 3), u16::from(b'X')), changed("cXab", 2));
        assert_eq!(character(&text, chosen(0, 3, 3), u16::from(b'z')), changed("z", 1));
        assert_eq!(character(&text, chosen(0, 1, 3), BACKSPACE), changed("ab", 0));
        assert_eq!(character(&text, chosen(2, 2, 3), BACKSPACE), changed("cb", 1));
        assert_eq!(character(&text, chosen(0, 0, 3), BACKSPACE), Some(Edited::Same));
        assert_eq!(character(&text, chosen(0, 0, 3), 0x0D), None);
        assert_eq!(character(&text, chosen(0, 0, 3), 0x3042), None);
        assert_eq!(character(&[0x3042], chosen(0, 0, 1), u16::from(b'a')), None);
    }

    #[test]
    fn delete_removes_the_next_character() {
        let text = units("hello");
        assert_eq!(delete(&text, chosen(4, 4, 5)), changed("hell", 4));
        assert_eq!(delete(&text, chosen(5, 5, 5)), Some(Edited::Same));
        assert_eq!(delete(&text, chosen(1, 3, 5)), None);
    }

    /// guest/editline.golden の click と press: 幅 6 の 4 文字で、余白 1。
    #[test]
    fn a_click_takes_the_nearest_boundary() {
        let ends = [6, 12, 18, 24];
        for (x, caret) in [(1, 0), (3, 0), (4, 1), (5, 1), (6, 1), (10, 2), (20, 3), (100, 4)] {
            assert_eq!(position(x - 1, &ends), caret, "x={x}");
        }
        assert_eq!(position(-5, &ends), 0);
        assert_eq!(position(9, &[]), 0);
    }

    #[test]
    fn motions_stay_inside_the_text() {
        for at in 0..=5 {
            for key in [Motion::Home, Motion::End, Motion::Left, Motion::Right] {
                assert!(motion(5, chosen(at, at, 5), key).is_some_and(|to| to <= 5));
            }
        }
        assert_eq!(motion(5, chosen(2, 2, 5), Motion::Right), Some(3));
        assert_eq!(motion(5, chosen(1, 3, 5), Motion::Home), None);
    }
}
