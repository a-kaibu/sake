//! NE のメニューの雛形 (古い形、文字列は ANSI) を、PE の資源の形 (文字列は UTF-16) にする。

use crate::cursor::Cursor;

/// 項目が別のメニューを開く (MF_POPUP)。
const POPUP: u16 = 0x10;
/// その段の最後の項目 (MF_END)。
const LAST: u16 = 0x80;
/// サブメニューの入れ子の深さの限り。
const DEPTH: u8 = 16;

/// ANSI の文字列を UTF-16 にするもの (コードページは呼ぶ側が知る)。
pub trait Widen {
    /// ANSI の `text` の UTF-16。変えられなければ `None`。
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<Vec<u16>>)]
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>>;
}

/// NE のメニューの雛形 `bytes` を、PE の資源の形にする。
///
/// # 契約
/// - 拒む: 頭の版が 0 でないか、途中で終わるか、入れ子が深すぎるか、`widen` が変えられない文字列なら `None`
/// - 後: 同じ旗と番号の項目で、文字列だけが UTF-16 の雛形 @test(a_menu_keeps_its_items) @test(menus_of_any_shape_are_widened)
///
/// 篩型で絞らない: 中身はファイルが決める (読めなければ None で返す)
pub fn widened<W: Widen>(bytes: &[u8], widen: &W) -> Option<Vec<u8>> {
    let mut from = Cursor::at(bytes, 0)?;
    let version = from.word()?;
    let offset = from.word()?;
    if version != 0 {
        return None;
    }
    let mut out = [version.to_le_bytes(), offset.to_le_bytes()].concat();
    from.bytes(usize::from(offset))?;
    out.resize(out.len().checked_add(usize::from(offset))?, 0);
    level(&mut from, &mut out, widen, DEPTH)?;
    Some(out)
}

/// 一つの段の項目を、最後の項目まで写す。
///
/// # 契約
/// - 拒む: [`widened`] の拒むもの
/// - 後: 段の項目と、その下の段を写す @test(menus_of_any_shape_are_widened)
/// - 変える: from, out
/// - 失敗: 変えうる from, out — 途中の項目で止まる
///
/// 篩型で絞らない: 中身はファイルが決める (読めなければ None で返す)
fn level<W: Widen>(from: &mut Cursor<'_>, out: &mut Vec<u8>, widen: &W, depth: u8) -> Option<()> {
    let below = depth.checked_sub(1)?;
    loop {
        let flags = from.word()?;
        out.extend(flags.to_le_bytes());
        let popup = flags & POPUP != 0;
        if !popup {
            out.extend(from.word()?.to_le_bytes());
        }
        let text = from.text()?;
        out.extend(widen.widen(text)?.into_iter().chain([0]).flat_map(u16::to_le_bytes));
        if popup {
            level(from, out, widen, below)?;
        }
        if flags & LAST != 0 {
            return Some(());
        }
    }
}

#[cfg(test)]
mod tests;
