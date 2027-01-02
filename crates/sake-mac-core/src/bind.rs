//! 動的リンカが書く番地を決める。
//!
//! 自前に無い名前 (持たないライブラリの名前を含む) の取り込みは、読み込みでは断らず、名前ごとに別の、何も置かない番地を書く
//! ([`ABSENT`] から先)。呼ぶか読むかすれば例外になり、[`touched`] がその名前を答える。弱い取り込みも同じ
//! (本物のライブラリにある名前を 0 にすると、macOS と違う答えになる)。

use sake_macho::{Linking, Source, Value};
use sake_num::{Absent, OrAbsent as _};

/// C のライブラリ。
pub const LIBSYSTEM: &[u8] = b"/usr/lib/libSystem.B.dylib";
/// Objective-C のランタイム。
pub const LIBOBJC: &[u8] = b"/usr/lib/libobjc.A.dylib";

/// Security フレームワーク (名前は libSystem の頁にある)。
/// CoreServices (型の名前の定数は AppKit の頁にある)。
pub const CORESERVICES: &[u8] = b"/System/Library/Frameworks/CoreServices.framework/Versions/A/CoreServices";
/// Quartz (クイックルックの窓などのクラスは AppKit の頁にある)。
pub const QUARTZ: &[u8] = b"/System/Library/Frameworks/Quartz.framework/Versions/A/Quartz";
/// Security。
pub const SECURITY: &[u8] = b"/System/Library/Frameworks/Security.framework/Versions/A/Security";

/// 圧縮のライブラリ (名前は libSystem の頁にある)。
pub const LIBZ: &[u8] = b"/usr/lib/libz.1.dylib";
/// 文字コードの変換のライブラリ (名前は libSystem の頁にある)。
pub const LIBICONV: &[u8] = b"/usr/lib/libiconv.2.dylib";

/// 自前に無い名前に書く番地の始まり。ここから先には何も置かない。
pub const ABSENT: u64 = 0x7FFC_0000_0000;
/// 自前に無い名前一つの番地の幅 (名前の先の欄を読んでも、次の名前に届かない)。
const APART: u64 = 0x1000;

/// 自前に無い取り込みと、その代わりに書いた番地。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Absentee {
    /// 書いた番地。
    pub at: u64,
    /// 取り込む名前。
    pub name: Vec<u8>,
}

/// `address` に触れたのが、自前に無い名前なら、その名前。
///
/// # 契約
/// - 後: 名前の番地から次の名前の番地の前までは、その名前 @test(a_touched_address_names_its_import)
#[must_use]
pub fn touched(absent: &[Absentee], address: u64) -> Option<&[u8]> {
    let found = absent.iter().find(|absentee| address.checked_sub(absentee.at).is_some_and(|past| past < APART))?;
    Some(&found.name)
}

/// `linking` を置くための書き込みと、自前に無い取り込み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    /// 書き換えの順の書き込み。
    pub writes: Vec<Write>,
    /// 取り込みの順の、自前に無い名前。
    pub absent: Vec<Absentee>,
}

/// 書けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unbound<'a> {
    /// ライブラリでない所 (自身や全部の中) から探す名前。
    Source(&'a [u8]),
    /// 表に無い番号の取り込み。
    Import(usize),
}

/// 一か所へ書く 8 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    /// 書く番地。
    pub at: u64,
    /// 書く値。
    pub value: u64,
}

/// `linking` の書き換えを、`slide` だけずらして置いた実行ファイルへ行う書き込み。`symbol` はライブラリと名前からの番地。
///
/// # 契約
/// - 拒む: ライブラリでない所の名前、表に無い番号の取り込み @test(writes_match_a_slow_count)
/// - 後: 書き換えの順の書き込みと、無い名前の番地 @test(writes_match_a_slow_count)
///
/// # Errors
/// 上の拒む条件なら [`Unbound`]。
pub fn writes<'a>(linking: &Linking<'a>, slide: u64, symbol: impl Fn(&[u8], &[u8]) -> Option<u64>) -> Result<Bound, Unbound<'a>> {
    let (mut targets, mut absent) = (Vec::new(), Vec::new());
    let mut free = ABSENT;
    for import in &linking.imports {
        let Source::Library(number) = import.source else { return Err(Unbound::Source(import.name)) };
        // (番号は、表を読むときに範囲を確かめてある)
        let library = linking.libraries.get(number).ok_or(Unbound::Source(import.name))?;
        let target = symbol(library.name, import.name).absent_with(Absent::NotFound, || {
            let at = free;
            free = free.saturating_add(APART);
            absent.push(Absentee { at, name: import.name.to_vec() });
            at
        });
        targets.push(target);
    }
    let mut writes = Vec::new();
    for fixup in &linking.fixups {
        let value = match fixup.value {
            Value::Rebase(target) => target.wrapping_add(slide),
            // (取り込みの番号は、表を読むときに範囲を確かめてある)
            Value::Bind { import, addend } => targets.get(import).ok_or(Unbound::Import(import))?.wrapping_add(addend),
        };
        writes.push(Write { at: fixup.at.wrapping_add(slide), value });
    }
    Ok(Bound { writes, absent })
}

#[cfg(test)]
mod tests;
