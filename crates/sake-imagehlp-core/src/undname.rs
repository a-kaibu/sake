//! MSVC の修飾名を読める形に戻す (dbghelp の UnDecorateSymbolName と、msvcrt の __unDName)。
//!
//! 修飾名の文法で読む。`?` 名前 修飾 `@` 符号化 (関数・データ・vftable・RTTI・thunk)。型は 1 字の符号で、数字は前に出た名前
//! (引数の並びでは前に出た型) を指し直す。テンプレートの引数は別の表を持つ。
//!
//! 書き方は Windows の戻し方の癖のまま (`(__cdecl*name)`、後置の `const ` の後の空白、`> >`)。読めない名前はそのまま返る。

pub mod api;
mod cursor;
mod function;
mod model;
mod names;
mod render;
mod symbol;
mod tables;
mod template;
#[cfg(test)]
mod tests;
mod types;

use cursor::Reader;
use sake_num::{Absent, OrAbsent as _};

/// UNDNAME_* の旗。
pub mod flag {
    /// 語の頭の `__` を除く。
    pub const NO_LEADING_UNDERSCORES: u32 = 0x1;
    /// `__cdecl` などの語を書かない。
    pub const NO_MS_KEYWORDS: u32 = 0x2;
    /// 戻り値の型を書かない。
    pub const NO_FUNCTION_RETURNS: u32 = 0x4;
    /// 呼び出し規約を書かない。
    pub const NO_ALLOCATION_LANGUAGE: u32 = 0x10;
    /// `this` の MS の修飾を書かない。
    pub const NO_MS_THISTYPE: u32 = 0x20;
    /// `this` の const と volatile を書かない。
    pub const NO_CV_THISTYPE: u32 = 0x40;
    /// `public: ` などを書かない。
    pub const NO_ACCESS_SPECIFIERS: u32 = 0x80;
    /// 例外の指定を書かない。
    pub const NO_THROW_SIGNATURES: u32 = 0x100;
    /// `static ` と `virtual ` を書かない。
    pub const NO_MEMBER_TYPE: u32 = 0x200;
    /// 名前だけ。
    pub const NAME_ONLY: u32 = 0x1000;
    /// 全体を型の符号化として読む (type_info::name)。
    pub const TYPE_ONLY: u32 = 0x2000;
}

/// 一つの引数の並び (テンプレートか関数) に作る字の上限。指し直しは段ごとに長さを倍にできる。
pub(crate) const OUT_MAX: usize = 0x1_0000;

/// `mangled` を `flags` のとおりに戻す。読める修飾名でなければ `None`。
///
/// # 契約
/// - 後: 全体を読み切ったときだけ答える @test(sake::guests undname::the_default_host_matches_windows)
#[must_use]
pub fn undname(mangled: &[u8], flags: u32) -> Option<Vec<u8>> {
    let mut reader = Reader::new(mangled, flags);
    let out = if flags & flag::TYPE_ONLY != 0 {
        reader.data_type()?
    } else if let Some(cut) = cut_short(mangled, reader.flag(flag::NAME_ONLY)) {
        return Some(cut);
    } else {
        reader.symbol()?
    };
    reader.done().then_some(out)
}

/// 名前の途中で終わる修飾名の答え (`??` と `?名前`)。名前だけの指定は欠けた所の `??` を書かない。
fn cut_short(mangled: &[u8], name_only: bool) -> Option<Vec<u8>> {
    if mangled == b"??" {
        return Some(if name_only { b" ?? ".to_vec() } else { b" ?? ?? ".to_vec() });
    }
    let name = mangled.strip_prefix(b"?")?;
    let first = name.first()?;
    let plain = !first.is_ascii_digit() && name.iter().all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_');
    let lead: &[u8] = if name_only { b"" } else { b" ?? " };
    plain.then(|| [lead, name].concat())
}

/// 戻した名前。読めない名前はそのまま、空の名前は ` ?? `。
///
/// # 契約
/// - 後: 上の通り @test(an_unknown_name_is_itself)
#[must_use]
pub fn undecorate(mangled: &[u8], flags: u32) -> Vec<u8> {
    if mangled.is_empty() {
        return b" ?? ".to_vec();
    }
    undname(mangled, flags).absent_with(Absent::Declined, || mangled.to_vec())
}
