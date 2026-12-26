//! 動的リンカが書く番地を決める。
//!
//! 読み込めるライブラリは自前で持つ [`LIBSYSTEM`]・[`LIBOBJC`]・`Foundation`・`CoreFoundation`・`AppKit` だけ。名前を解けない取り込みは、弱いものでも誤りにする
//! (本物のライブラリにある名前を 0 にすると、macOS と違う答えになる)。

use sake_macho::{Linking, Source, Value};

use crate::appkit::library::APPKIT;
use crate::foundation::library::{COREFOUNDATION, FOUNDATION};

/// C のライブラリ。
pub const LIBSYSTEM: &[u8] = b"/usr/lib/libSystem.B.dylib";
/// Objective-C のランタイム。
pub const LIBOBJC: &[u8] = b"/usr/lib/libobjc.A.dylib";

/// 書けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unbound<'a> {
    /// 自前で持たないライブラリを読み込む。
    Library(&'a [u8]),
    /// 無い名前を取り込む。
    Symbol(&'a [u8]),
    /// ライブラリでない所 (自身や全部の中) から探す名前。
    Source(&'a [u8]),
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
/// - 拒む: 持たないライブラリ、無い名前、ライブラリでない所の名前 @test(writes_match_a_slow_count)
/// - 後: 書き換えの順の書き込み @test(writes_match_a_slow_count)
///
/// # Errors
/// 上の拒む条件なら [`Unbound`]。
///
/// 篩型で絞らない: ずらす量はどの値でも (番地は 2^64 で回り、置けない番地は書くときに断る)
pub fn writes<'a>(linking: &Linking<'a>, slide: u64, symbol: impl Fn(&[u8], &[u8]) -> Option<u64>) -> Result<Vec<Write>, Unbound<'a>> {
    if let Some(other) = linking.libraries.iter().find(|library| ![LIBSYSTEM, LIBOBJC, FOUNDATION, COREFOUNDATION, APPKIT].contains(&library.name)) {
        return Err(Unbound::Library(other.name));
    }
    let mut targets = Vec::new();
    for import in &linking.imports {
        let Source::Library(number) = import.source else { return Err(Unbound::Source(import.name)) };
        // (番号は、表を読むときに範囲を確かめてある)
        let library = linking.libraries.get(number).ok_or(Unbound::Source(import.name))?;
        targets.push(symbol(library.name, import.name).ok_or(Unbound::Symbol(import.name))?);
    }
    let mut writes = Vec::new();
    for fixup in &linking.fixups {
        let value = match fixup.value {
            Value::Rebase(target) => target.wrapping_add(slide),
            // (取り込みの番号は、表を読むときに範囲を確かめてある)
            Value::Bind { import, addend } => targets.get(import).ok_or(Unbound::Symbol(b""))?.wrapping_add(addend),
        };
        writes.push(Write { at: fixup.at.wrapping_add(slide), value });
    }
    Ok(writes)
}

#[cfg(test)]
mod tests;
