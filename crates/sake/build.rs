//! 測った出力 (guest/) から、本体が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) は、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。1252 の似た文字の表 (`OUT_DIR/bestfit_table.rs`、build/bestfit.rs) は guest/bestfit.golden から作る。GetDeviceCaps の表
//! (`OUT_DIR/devcaps_table.rs`) と標準のパレット (`OUT_DIR/palette_table.rs`) と中間調のパレット (`OUT_DIR/halftone_table.rs`、build/halftone.rs) と文字セットの組 (`OUT_DIR/charset_table.rs`、build/charsets.rs) と標準のオブジェクト (`OUT_DIR/stock_table.rs`) も、Windows 実機の出力 guest/devcaps.golden (と guest/dibcaps.golden)・guest/palette.golden・guest/halftone.golden・guest/charset.golden・guest/stock.golden から作る (build/indexed.rs)。
//! 文字の種類と大文字・小文字の写しの表 (`OUT_DIR/ctype_table.rs`) も guest/ctype.golden と guest/casemap.golden から作る (build/ctype.rs)。
//! Windows の DLL の export の名前の表 (`OUT_DIR/exports_table.rs`) も guest/exports*.golden から作る (build/exports.rs)。
//! ASCII の文字の並べ方の重みの表 (`OUT_DIR/sortkey_table.rs`) も guest/sortkey.golden から作り、日本語の 2 バイトの文字の重みの表
//! (`OUT_DIR/sortkey_japanese_table.rs`) は guest/sortkeyja.ja-golden から作る (build/sortkey.rs)。
//! 932 の一つだけのバイトのキーの表 (`OUT_DIR/sortkey_lone_table.rs`) は guest/lonebyte.ja-golden から作る。
//! 932 の ASCII でない文字の主の重みの表 (`OUT_DIR/sortkey932_table.rs`) は guest/sortkey932.txt (808 の日本語の Windows) から作る。
//! 書体の列挙の表 (`OUT_DIR/fontlist_table.rs`) も guest/fontenum.golden (CI の 1252 の Windows) と guest/fontenum.932.txt
//! (932 の日本語の Windows の PC で測った出力)、家族の列挙の表は guest/fontfam.ja-golden (932 の 808 の PC)、W の列挙の表は guest/widefont.ja-golden と guest/meiryow.ja-golden (同じ PC) と guest/fontfamw.golden (CI) から作る (build/fontlist.rs)。
//! ビットマップの書体の寸法の表 (`OUT_DIR/raster_table.rs`)
//! と DrawTextW の制御文字の幅の表 (`OUT_DIR/control_table.rs`) も guest/wiztext.ja-golden から作る (build/wizfont.rs)。
//! EnumSystemLocalesEx の地域と GetLocaleInfoEx の値の表 (`OUT_DIR/locale_names_table.rs`) も guest/localesex.golden から
//! 作る (build/localenames.rs)。
//! 地域の番号と名前の表 (`OUT_DIR/locale_ids_table.rs`) は guest/localetab.golden から、8.3 の名前の OEM の大文字の表
//! (`OUT_DIR/oem_upper_table.rs`) は guest/localeids.golden から、番号の表に無い書き方の表
//! (`OUT_DIR/locale_alias_table.rs`) は guest/localeform.golden から作る (build/localeids.rs)。
//!
//! 寸法を全て測ったフォントの表 (`OUT_DIR/measured_fonts_table.rs`) は
//! guest/dxfont.golden と guest/dxfont.ja-golden から作る (build/dxfont.rs)。
//! 日本語のシェルのダイアログの書体の寸法の表 (`OUT_DIR/shell_font_table.rs`) は guest/shelldlg.ja-golden と guest/shelllink.golden から作る (build/shellfont.rs)。
//!
//! 重なる字の三色の濃さの組の表 (`OUT_DIR/joined_table.rs`) は標本の組から数える (build/joined.rs)。

#[path = "build/exports.rs"]
mod exports;
#[path = "build/fontlist.rs"]
mod fontlist;
#[path = "build/fontnames.rs"]
mod fontnames;
#[path = "build/bestfit.rs"]
mod bestfit;
#[path = "build/cp932.rs"]
mod cp932;
#[path = "build/ctype.rs"]
mod ctype;
#[path = "build/dxfont.rs"]
mod dxfont;
#[path = "build/charsets.rs"]
mod charsets;
#[path = "build/halftone.rs"]
mod halftone;
#[path = "build/indexed.rs"]
mod indexed;
#[path = "build/localeids.rs"]
mod localeids;
#[path = "build/localenames.rs"]
mod localenames;
#[path = "build/sortkey.rs"]
mod sortkey;
#[path = "build/joined.rs"]
mod joined;
#[path = "build/wizfont.rs"]
mod wizfont;
#[path = "build/shellfont.rs"]
mod shellfont;

use std::{
    error::Error,
    fs,
    path::Path,
};

use sake_tablegen::{Done, emit, of, pair, read, write};

/// export の名前の表 (guest/exports*.golden の全てから) と、序数の表。
fn exports_table(guest: &Path, out: &Path) -> Done {
    let text = exports::goldens(guest)?.iter().map(|golden| read(golden)).collect::<Result<String, _>>()?;
    write(out, "exports_table.rs", &of("exports*.golden", exports::generate(&text))?)?;
    emit(out, &guest.join("ordinals.golden"), "ordinals_table.rs", exports::generate_ordinals)
}

/// 並べ方の重みの表: ASCII・日本語の 2 バイトの文字・932 の一つだけのバイト・932 の主の重み。
fn sortkey_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("sortkey.golden"), "sortkey_table.rs", sortkey::generate)?;
    emit(out, &guest.join("sortkeyja.ja-golden"), "sortkey_japanese_table.rs", sortkey::japanese)?;
    emit(out, &guest.join("lonebyte.ja-golden"), "sortkey_lone_table.rs", sortkey::lone)?;
    emit(out, &guest.join("sortkey932.txt"), "sortkey932_table.rs", sortkey::generate_932)
}

/// 書体の列挙の表: guest/fontenum.golden (1252)・fontenum.932.txt (932)・fontfam.ja-golden (932 の家族)・widefont.ja-golden と meiryow.ja-golden (932 の W)・fontfamw.golden (1252 の W の家族)。
fn fontlist_tables(guest: &Path, out: &Path) -> Done {
    let bytes = |name: &str| -> Result<Vec<u8>, Box<dyn Error>> {
        let golden = guest.join(name);
        println!("cargo:rerun-if-changed={}", golden.display());
        Ok(fs::read(golden)?)
    };
    let mut table = of("fontenum.golden", fontlist::generate(&bytes("fontenum.golden")?, 1252, ""))?;
    table.push_str(&of("fontenum.932.txt", fontlist::generate(&bytes("fontenum.932.txt")?, 932, "_932"))?);
    table.push_str(&of("fontfam.ja-golden", fontlist::generate_families(&bytes("fontfam.ja-golden")?))?);
    let [gothic, meiryo] = ["widefont.ja-golden", "meiryow.ja-golden"].map(|name| read(&guest.join(name)));
    table.push_str(&of("W の書体の列挙", fontlist::wide::generate(&[("ＭＳ ゴシック", &gothic?), ("メイリオ", &meiryo?)]))?);
    table.push_str(&of("fontfamw.golden", fontlist::wide::generate_families(&bytes("fontfamw.golden")?))?);
    write(out, "fontlist_table.rs", &table)
}

/// フォントごとの測った値 (1252 と 932)。
fn dxfont_tables(guest: &Path, out: &Path) -> Done {
    pair(guest, out, ["dxfont.golden", "dxfont.ja-golden"], "measured_fonts_table.rs", dxfont::fonts)
}

/// 番号で引く表: GetDeviceCaps・標準のパレットとオブジェクト。
fn indexed_tables(guest: &Path, out: &Path) -> Done {
    pair(guest, out, ["devcaps.golden", "dibcaps.golden"], "devcaps_table.rs", indexed::device_caps)?;
    emit(out, &guest.join("palette.golden"), "palette_table.rs", indexed::default_palette)?;
    emit(out, &guest.join("stock.golden"), "stock_table.rs", indexed::stock_objects)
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

/// 文字の表: 932 とコードページ・文字の置き換え・種類・文字セットの組・書体の名前。
fn letter_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    write(out, "cp932_table.rs", &of("cp932.golden", cp932::generate(cp932))?)?;
    write(out, "pages_table.rs", &of("cp932.golden", cp932::pages(cp932))?)?;
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    pair(guest, out, ["ctype.golden", "casemap.golden"], "ctype_table.rs", ctype::generate)?;
    emit(out, &guest.join("charset.golden"), "charset_table.rs", charsets::generate)?;
    emit(out, &guest.join("fontnames.932.txt"), "fontnames_table.rs", fontnames::generate)
}

/// 日本語版 Windows の、ビットマップの書体・制御文字・書体のつなぎの表。`cp932` は guest/cp932.golden の中身。
fn wizard_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    emit(out, &guest.join("wiztext.ja-golden"), "raster_table.rs", wizfont::raster)?;
    emit(out, &guest.join("wiztext.ja-golden"), "control_table.rs", wizfont::controls)?;
    emit(out, &guest.join("linkdraw.ja-golden"), "linked_table.rs", |golden| wizfont::linked(golden, cp932))
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    let cp932 = read(&guest.join("cp932.golden"))?;
    letter_tables(guest, out, &cp932)?;
    wizard_tables(guest, out, &cp932)?;
    indexed_tables(guest, out)?;
    exports_table(guest, out)?;
    fontlist_tables(guest, out)?;
    dxfont_tables(guest, out)?;
    sortkey_tables(guest, out)?;
    locale_tables(guest, out)?;
    emit(out, &guest.join("halftone.golden"), "halftone_table.rs", halftone::generate)?;
    pair(guest, out, ["shelldlg.ja-golden", "shelllink.golden"], "shell_font_table.rs", shellfont::fonts)?;
    write(out, "joined_table.rs", &joined::generate()?)
}
