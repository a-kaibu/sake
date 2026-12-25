//! 測った出力 (guest/) から、本体が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) は、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。1252 の似た文字の表 (`OUT_DIR/bestfit_table.rs`、build/bestfit.rs) は guest/bestfit.golden から作る。
//! 文字の種類と大文字・小文字の写しの表 (`OUT_DIR/ctype_table.rs`) も guest/ctype.golden と guest/casemap.golden から作る (build/ctype.rs)。
//! Windows の DLL の export の名前の表 (`OUT_DIR/exports_table.rs`) も guest/exports*.golden から作る (build/exports.rs)。x64 の版との
//! 違いの表 (`OUT_DIR/x64_exports_table.rs`) は guest/x64exports.golden と合わせて作る。
//! ASCII の文字の並べ方の重みの表 (`OUT_DIR/sortkey_table.rs`) も guest/sortkey.golden から作り、日本語の 2 バイトの文字の重みの表
//! (`OUT_DIR/sortkey_japanese_table.rs`) は guest/sortkeyja.ja-golden から作る (build/sortkey.rs)。
//! 932 の一つだけのバイトのキーの表 (`OUT_DIR/sortkey_lone_table.rs`) は guest/lonebyte.ja-golden から作る。
//! 932 の ASCII でない文字の主の重みの表 (`OUT_DIR/sortkey932_table.rs`) は guest/sortkey932.txt (808 の日本語の Windows) から作る。
//! EnumSystemLocalesEx の地域と GetLocaleInfoEx の値の表 (`OUT_DIR/locale_names_table.rs`) も guest/localesex.golden から
//! 作る (build/localenames.rs)。
//! 地域の番号と名前の表 (`OUT_DIR/locale_ids_table.rs`) は guest/localetab.golden から、8.3 の名前の OEM の大文字の表
//! (`OUT_DIR/oem_upper_table.rs`) は guest/localeids.golden から、番号の表に無い書き方の表
//! (`OUT_DIR/locale_alias_table.rs`) は guest/localeform.golden から作る (build/localeids.rs)。

#[path = "build/exports.rs"]
mod exports;
#[path = "build/bestfit.rs"]
mod bestfit;
#[path = "build/cp932.rs"]
mod cp932;
#[path = "build/ctype.rs"]
mod ctype;
#[path = "build/localeids.rs"]
mod localeids;
#[path = "build/localenames.rs"]
mod localenames;
#[path = "build/sortkey.rs"]
mod sortkey;

use std::path::Path;

use sake_tablegen::{Done, emit, of, pair, read, write};

/// export の名前の表 (guest/exports*.golden の全てから) と、x64 の版との違いの表、序数の表。
fn exports_table(guest: &Path, out: &Path) -> Done {
    let text = exports::goldens(guest)?.iter().map(|golden| read(golden)).collect::<Result<String, _>>()?;
    write(out, "exports_table.rs", &of("exports*.golden", exports::generate(&text))?)?;
    emit(out, &guest.join("x64exports.golden"), "x64_exports_table.rs", |wide| exports::generate_wide(&text, wide))?;
    emit(out, &guest.join("ordinals.golden"), "ordinals_table.rs", exports::generate_ordinals)
}

/// 並べ方の重みの表: ASCII・日本語の 2 バイトの文字・932 の一つだけのバイト・932 の主の重み。
fn sortkey_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("sortkey.golden"), "sortkey_table.rs", sortkey::generate)?;
    emit(out, &guest.join("sortkeyja.ja-golden"), "sortkey_japanese_table.rs", sortkey::japanese)?;
    emit(out, &guest.join("lonebyte.ja-golden"), "sortkey_lone_table.rs", sortkey::lone)?;
    emit(out, &guest.join("sortkey932.txt"), "sortkey932_table.rs", sortkey::generate_932)
}

/// 地域の名前・並べ方の違う地域・既定の地域・番号・別の書き方・OEM の大文字の表。
fn locale_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("localesex.golden"), "locale_names_table.rs", localenames::generate)?;
    emit(out, &guest.join("localealt.golden"), "locale_alternates_table.rs", localenames::alternates)?;
    emit(out, &guest.join("localedef.golden"), "locale_defaults_table.rs", localenames::defaults)?;
    emit(out, &guest.join("localetab.golden"), "locale_ids_table.rs", localeids::generate)?;
    emit(out, &guest.join("localeids.golden"), "oem_upper_table.rs", localeids::oem_upper)?;
    pair(guest, out, ["localeform.golden", "localetab.golden"], "locale_alias_table.rs", localeids::aliases)
}

/// 文字の表: 932 とコードページ・文字の置き換え・種類。
fn letter_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    write(out, "cp932_table.rs", &of("cp932.golden", cp932::generate(cp932))?)?;
    write(out, "pages_table.rs", &of("cp932.golden", cp932::pages(cp932))?)?;
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    pair(guest, out, ["ctype.golden", "casemap.golden"], "ctype_table.rs", ctype::generate)
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    let cp932 = read(&guest.join("cp932.golden"))?;
    letter_tables(guest, out, &cp932)?;
    exports_table(guest, out)?;
    sortkey_tables(guest, out)?;
    locale_tables(guest, out)
}
