//! 一行の Edit の文字と選択の、キーとマウスの入力での変わり方の計算。状態を読まず、書き戻さない。
//!
//! Windows 実機 (guest/editline.golden) で測った範囲だけを答え、他は `None`。
//! - WM_CHAR の 0x20 から 0x7E の文字は、選択を替えて (空の選択ならそこへ入れて)、その後ろにキャレットを置く。
//! - WM_CHAR の 8 (Backspace) は、選択があれば消し、無ければ前の一文字を消す。先頭では何もしない。
//! - VK_DELETE は、空の選択の後ろの一文字を消す。終わりでは何もしない。
//! - VK_HOME・VK_END・VK_LEFT・VK_RIGHT は、空の選択のキャレットを動かす。
//! - クリックは、押した位置に最も近い文字の境目 (ちょうど中ほどなら後ろ) にキャレットを置く。

use crate::selection::Selection;

#[cfg(test)]
mod tests;

/// 文字を消す WM_CHAR (Backspace)。
const BACKSPACE: u16 = 0x08;

/// 入力の後の文字と選択。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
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
pub enum Motion {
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
#[must_use]
pub fn character(units: &[u16], selection: Selection, unit: u16) -> Option<Edited> {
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
#[must_use]
pub fn delete(units: &[u16], selection: Selection) -> Option<Edited> {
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
#[must_use]
pub const fn motion(len: u32, selection: Selection, motion: Motion) -> Option<u32> {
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
#[must_use]
pub fn position(offset: i64, ends: &[i64]) -> u32 {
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
