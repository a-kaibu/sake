//! PSH_USEPSTARTPAGE の始めのページの題名の照らし合わせ (Windows 実機 guest/sheetstart.golden)。
//!
//! 題名は lstrcmpi と同じに大文字と小文字を区別せず、同じ題名のページが二つ以上あれば後ろのページ、無ければ初めのページ。

use sake_winapi::encoding::Encoding;

/// ゲストから読んだ題名か始めのページの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    /// 終わりの 0 を除いた単位。ANSI は一バイトが一単位。
    pub units: Vec<u16>,
    /// 文字種。
    pub encoding: Encoding,
}

/// 照らし合わせの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// 同じ名前。
    Same,
    /// 違う名前。
    Different,
    /// ASCII の他の字があり、そのまま同じではない (大文字と小文字の畳み方を測っていない)。
    Unmeasured,
}

/// `name` と `title` を照らし合わせる。
///
/// # 契約
/// - 後: ASCII だけなら大文字と小文字を畳んで比べ、他は同じ幅の同じ単位だけが `Same` @proptest(ascii_names_ignore_case) @proptest(other_names_need_the_same_units)
#[must_use]
pub fn compare(name: &Text, title: &Text) -> Match {
    let ascii = |text: &Text| text.units.iter().all(|&unit| unit < 0x80);
    let folded = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_lowercase()),
        Err(core::num::TryFromIntError { .. }) => unit,
    };
    if ascii(name) && ascii(title) {
        return if name.units.iter().map(|&unit| folded(unit)).eq(title.units.iter().map(|&unit| folded(unit))) { Match::Same } else { Match::Different };
    }
    if name == title { Match::Same } else { Match::Unmeasured }
}

/// 題名 `titles` のページから、名前 `name` で指定した始めのページの番号。測っていない照らし合わせがあれば `None`。
///
/// # 契約
/// - 後: 同じ題名の一番後ろのページ、無ければ 0 @proptest(the_last_same_title_starts)
#[must_use]
pub fn chosen(name: &Text, titles: &[Text]) -> Option<u32> {
    let mut found = 0;
    for (index, title) in (0_u32..).zip(titles) {
        match compare(name, title) {
            Match::Same => found = index,
            Match::Different => {}
            Match::Unmeasured => return None,
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests;
