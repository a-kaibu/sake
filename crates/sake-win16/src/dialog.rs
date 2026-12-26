//! NE のダイアログの雛形 (古い形、文字列は ANSI) を、PE の資源の形 (DLGTEMPLATE、文字列は UTF-16) にする。

#[cfg(test)]
mod tests;

use crate::cursor::Cursor;
use crate::menu::Widen;

/// 雛形の様式の DS_SETFONT (書体の大きさと名前が続く)。
const SET_FONT: u32 = 0x40;
/// 番号の前に置くバイト。
const ORDINAL: u8 = 0xFF;
/// コントロールのクラスを番号で指すバイトの下限 (0x80 のボタンから)。
const CLASS_ATOM: u8 = 0x80;
/// PE で番号の前に置く語。
const WIDE_ORDINAL: u16 = 0xFFFF;

/// NE のダイアログの雛形 `bytes` を、PE の資源の形にする。
///
/// # 契約
/// - 拒む: 途中で終わるか、`widen` が変えられない文字列か、番号で指せないクラスなら `None`
/// - 後: 同じ様式・位置・番号の項目で、拡張の様式は 0、文字列が UTF-16 の雛形 @test(a_dialog_keeps_its_controls) @test(dialogs_of_any_shape_are_widened)
///
/// 篩型で絞らない: 中身はファイルが決める (読めなければ None で返す)
pub fn widened<W: Widen>(bytes: &[u8], widen: &W) -> Option<Vec<u8>> {
    let mut from = Cursor::at(bytes, 0)?;
    let style = from.double()?;
    let count = from.byte()?;
    let mut out = Vec::new();
    out.extend(style.to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend(u16::from(count).to_le_bytes());
    for _ in 0..4 {
        out.extend(from.word()?.to_le_bytes());
    }
    // メニュー、クラス、題名。
    for _ in 0..3 {
        name(&mut from, &mut out, widen)?;
    }
    if style & SET_FONT != 0 {
        out.extend(from.word()?.to_le_bytes());
        text(from.text()?, &mut out, widen)?;
    }
    for _ in 0..count {
        control(&mut from, &mut out, widen)?;
    }
    Some(out)
}

/// 一つのコントロールを写す。
///
/// # 契約
/// - 拒む: [`widened`] の拒むもの
/// - 後: 4 バイトに揃えた PE の項目 @test(dialogs_of_any_shape_are_widened)
/// - 変える: from, out
/// - 失敗: 変えうる from, out — 途中の欄で止まる
///
/// 篩型で絞らない: 中身はファイルが決める (読めなければ None で返す)
fn control<W: Widen>(from: &mut Cursor<'_>, out: &mut Vec<u8>, widen: &W) -> Option<()> {
    let [left, top, width, height, id] = [from.word()?, from.word()?, from.word()?, from.word()?, from.word()?];
    let style = from.double()?;
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(style.to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    for value in [left, top, width, height, id] {
        out.extend(value.to_le_bytes());
    }
    let mut ahead = *from;
    let first = ahead.byte()?;
    if first >= CLASS_ATOM && first != ORDINAL {
        *from = ahead;
        out.extend(WIDE_ORDINAL.to_le_bytes());
        out.extend(u16::from(first).to_le_bytes());
    } else {
        name(from, out, widen)?;
    }
    name(from, out, widen)?;
    let extra = from.byte()?;
    out.extend(u16::from(extra).to_le_bytes());
    out.extend_from_slice(from.bytes(usize::from(extra))?);
    Some(())
}

/// 名前か番号の欄 (0xFF と番号、または 0 で終わる文字列) を写す。
///
/// # 契約
/// - 拒む: [`widened`] の拒むもの
/// - 後: 番号は 0xFFFF と番号、文字列は UTF-16 と終わりの 0 @test(a_dialog_keeps_its_controls)
/// - 変える: from, out
/// - 失敗: 変えうる from, out — 途中で止まる
fn name<W: Widen>(from: &mut Cursor<'_>, out: &mut Vec<u8>, widen: &W) -> Option<()> {
    let mut ahead = *from;
    if ahead.byte()? == ORDINAL {
        let number = ahead.word()?;
        *from = ahead;
        out.extend(WIDE_ORDINAL.to_le_bytes());
        out.extend(number.to_le_bytes());
        return Some(());
    }
    text(from.text()?, out, widen)
}

/// ANSI の文字列 `narrow` を UTF-16 と終わりの 0 にして足す。
///
/// # 契約
/// - 拒む: `widen` が変えられなければ `None`
/// - 後: UTF-16 と終わりの 0 @test(a_dialog_keeps_its_controls)
/// - 変える: out
/// - 失敗: 何も変えない
fn text<W: Widen>(narrow: &[u8], out: &mut Vec<u8>, widen: &W) -> Option<()> {
    out.extend(widen.widen(narrow)?.into_iter().chain([0]).flat_map(u16::to_le_bytes));
    Some(())
}
