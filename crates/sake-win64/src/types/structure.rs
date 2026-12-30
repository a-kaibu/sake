//! 構造体の、二つの幅の間の直し方。

use super::*;

/// 構造体の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 32 ビットの位置。
    pub narrow: usize,
    /// 64 ビットの位置。
    pub wide: usize,
    /// 種類。
    pub kind: Kind,
}

/// 構造体の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    /// 32 ビットの大きさ。
    pub narrow: usize,
    /// 64 ビットの大きさ。
    pub wide: usize,
    /// 欄。
    pub fields: Vec<Field>,
}

/// 構造体 `name` の形。
///
/// # 契約
/// - 拒む: 表に無いか、片方の幅にだけある欄を持てば `None` @test(sake-win64::types tests::a_missing_name_is_not_found)
/// - 後: 両方の大きさと欄 @test(sake-win64::types tests::a_window_class_changes_width)
#[must_use]
pub fn structure(name: &str) -> Option<Structure> {
    let mut columns = row(TABLE, "struct", name).or_else(|| row(SAKE, "struct", name))?;
    let narrow = columns.next()?.parse().ok()?;
    let wide = columns.next()?.parse().ok()?;
    let mut fields = Vec::new();
    for field in columns.next()?.split(',') {
        let mut parts = field.split(':');
        let narrow = parts.next()?.parse().ok()?;
        let wide = parts.next()?.parse().ok()?;
        fields.push(Field { narrow, wide, kind: Kind::parse(parts.next()?)? });
    }
    Some(Structure { narrow, wide, fields })
}

impl Structure {
    /// 64 ビットの構造体のバイト列 `wide` を、32 ビットの構造体にする。欄の間のすき間は 0。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、[`narrow_word`] の拒む欄があれば [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
    /// - 後: 32 ビットの大きさのバイト列。自分の大きさの欄は、64 ビットの大きさなら 32 ビットの大きさに変わる @test(sake-win64::types tests::a_window_class_changes_width)
    pub fn to_narrow(&self, wide: &[u8]) -> Result<Vec<u8>, Lost> {
        if wide.len() != self.wide {
            return Err(Lost::Length);
        }
        let mut narrow = vec![0; self.narrow];
        for field in &self.fields {
            match field.kind {
                Kind::Same(bytes) => copy(wide, field.wide, &mut narrow, field.narrow, bytes)?,
                Kind::OwnSize => put(&mut narrow, field.narrow, &resized(word(wide, field.wide)?, self.wide, self.narrow).to_le_bytes())?,
                // 構造体の欄の関数 (WNDCLASS の手続き) は、user32 が呼ぶときに番地から幅を見分けるので、番地として渡す。引数の関数は [`narrow_word`] が断る。
                Kind::Function => put(&mut narrow, field.narrow, &narrow_word(Kind::Pointer, long(wide, field.wide)?)?.to_le_bytes())?,
                kind @ (Kind::Handle | Kind::Pointer | Kind::Opaque | Kind::Interface | Kind::Signed | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_)) => put(&mut narrow, field.narrow, &narrow_word(kind, long(wide, field.wide)?)?.to_le_bytes())?,
            }
        }
        Ok(narrow)
    }

    /// 32 ビットの構造体のバイト列 `narrow` を、64 ビットの構造体 `wide` へ写す。欄の間のすき間は変えない。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、番地の先の形も変わる欄が 0 でなければ [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
    /// - 後: 欄は [`widen_word`] の値。自分の大きさの欄は、32 ビットの大きさなら 64 ビットの大きさに変わる @test(sake-win64::types tests::narrowing_and_widening_give_back_the_structure)
    /// - 失敗: 変えうる wide — 写せない欄の前の欄は写してある @test(sake-win64::types tests::what_does_not_fit_is_named)
    #[flux_rs::spec(fn(&Self, &[u8], &mut [u8]) -> Result<(), Lost>)]
    pub fn to_wide(&self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        if narrow.len() != self.narrow || wide.len() != self.wide {
            return Err(Lost::Length);
        }
        for field in &self.fields {
            match field.kind {
                Kind::Same(bytes) => copy(narrow, field.narrow, wide, field.wide, bytes)?,
                Kind::OwnSize => put(wide, field.wide, &resized(word(narrow, field.narrow)?, self.narrow, self.wide).to_le_bytes())?,
                kind @ (Kind::Handle | Kind::Pointer | Kind::Opaque | Kind::Function | Kind::Interface | Kind::Signed | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_)) => {
                    let value = word(narrow, field.narrow)?;
                    // 形の変わる先を指す番地は、語としては写せても先が 32 ビットの形なので、0 でなければ断る。
                    narrow_word(kind, widen_word(kind, value))?;
                    put(wide, field.wide, &widen_word(kind, value).to_le_bytes())?;
                }
            }
        }
        Ok(())
    }
}

/// 自分の大きさの欄 `value`。`from` なら `to` にし、他の値 (古い版の大きさか誤り) はそのまま渡して、関数に確かめさせる。
///
/// # 契約
/// - 後: `from` は `to`、他はそのまま @test(sake-win64::types tests::a_window_class_changes_width)
fn resized(value: u32, from: usize, to: usize) -> u32 {
    match u32::try_from(to) {
        Ok(to) if usize::try_from(value) == Ok(from) => to,
        _ => value,
    }
}

/// `bytes` の `at` の 4 バイトの語。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置の語 @test(sake-win64::types tests::a_window_class_changes_width)
pub(super) fn word(bytes: &[u8], at: usize) -> Result<u32, Lost> {
    bytes.get(at..).and_then(<[u8]>::first_chunk).copied().map(u32::from_le_bytes).ok_or(Lost::Length)
}

/// `bytes` の `at` の 8 バイトの語。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置の語 @test(sake-win64::types tests::a_window_class_changes_width)
pub(super) fn long(bytes: &[u8], at: usize) -> Result<u64, Lost> {
    bytes.get(at..).and_then(<[u8]>::first_chunk).copied().map(u64::from_le_bytes).ok_or(Lost::Length)
}

/// `bytes` の `at` に `value` を書く。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置だけが `value` @test(sake-win64::types tests::a_window_class_changes_width)
#[flux_rs::spec(fn(&mut [u8], usize, &[u8]) -> Result<(), Lost>)]
pub(super) fn put(bytes: &mut [u8], at: usize, value: &[u8]) -> Result<(), Lost> {
    copy(value, 0, bytes, at, value.len())
}

/// `from` の `start` から `len` バイトを、`to` の `at` へ写す。
///
/// # 契約
/// - 拒む: どちらかの範囲の外なら [`Lost::Length`]
/// - 後: `to` のその範囲だけが変わる @test(sake-win64::types tests::a_window_class_changes_width)
#[flux_rs::spec(fn(&[u8], usize, &mut [u8], usize, usize) -> Result<(), Lost>)]
fn copy(from: &[u8], start: usize, to: &mut [u8], at: usize, len: usize) -> Result<(), Lost> {
    let from = from.get(start..).and_then(|from| from.get(..len)).ok_or(Lost::Length)?;
    let to = to.get_mut(at..).and_then(|to| to.get_mut(..len)).ok_or(Lost::Length)?;
    to.copy_from_slice(from);
    Ok(())
}
