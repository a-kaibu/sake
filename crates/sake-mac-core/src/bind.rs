//! 動的リンカが書く番地を決める。
//!
//! 読み込めるライブラリは自前で持つ [`LIBSYSTEM`]・[`LIBOBJC`]・`Foundation`・`CoreFoundation`・`AppKit` と、名前を一つも持たない
//! `CoreGraphics` (関数は AppKit の頁にある) と、[`NAMELESS`] (macOS にあるので読み込みは成り、そこから取り込む名前があれば断る) だけ。名前を解けない取り込みは、弱いものでも誤りにする
//! (本物のライブラリにある名前を 0 にすると、macOS と違う答えになる)。

use sake_macho::{Linking, Source, Value};

use crate::appkit::library::{APPKIT, COREGRAPHICS};
use crate::foundation::library::{COREFOUNDATION, FOUNDATION};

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

/// macOS にあって、名前をまだ一つも持たないライブラリ。
pub const NAMELESS: [&[u8]; 1] = [b"/System/Library/Frameworks/Cocoa.framework/Versions/A/Cocoa"];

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
pub fn writes<'a>(linking: &Linking<'a>, slide: u64, symbol: impl Fn(&[u8], &[u8]) -> Option<u64>) -> Result<Vec<Write>, Unbound<'a>> {
    if let Some(other) = linking.libraries.iter().find(|library| ![LIBSYSTEM, LIBOBJC, FOUNDATION, COREFOUNDATION, APPKIT, COREGRAPHICS, CORESERVICES, QUARTZ, SECURITY, LIBZ, LIBICONV].contains(&library.name) && !NAMELESS.contains(&library.name)) {
        return Err(Unbound::Library(other.name));
    }
    let mut targets = Vec::new();
    for import in &linking.imports {
        let Source::Library(number) = import.source else { return Err(Unbound::Source(import.name)) };
        // (番号は、表を読むときに範囲を確かめてある)
        let library = linking.libraries.get(number).ok_or(Unbound::Source(import.name))?;
        let found = if NAMELESS.contains(&library.name) { None } else { symbol(library.name, import.name) };
        targets.push(found.ok_or(Unbound::Symbol(import.name))?);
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
