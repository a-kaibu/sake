//! `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。

#[path = "build/charsets.rs"]
mod charsets;
#[path = "build/joined.rs"]
mod joined;
#[path = "build/dxfont.rs"]
mod dxfont;
#[path = "build/fontlist.rs"]
mod fontlist;
#[path = "build/fontnames.rs"]
mod fontnames;
#[path = "build/shellfont.rs"]
mod shellfont;
#[path = "build/wizfont.rs"]
mod wizfont;

use std::path::Path;

use sake_tablegen::{Done, emit, of, pair, places, read, read_bytes, write};

/// 書体の列挙の表: guest/fontenum.golden (1252)・fontenum.932.txt (932)・fontfam.ja-golden (932 の家族)・widefont.ja-golden と meiryow.ja-golden (932 の W)・fontenumw.golden と fontenumwrest.golden (1252 の W)・fontfamw.golden (1252 の W の家族)。
fn fontlist_tables(guest: &Path, out: &Path) -> Done {
    let bytes = |name: &str| read_bytes(&guest.join(name));
    let mut table = of("fontenum.golden", fontlist::generate(&bytes("fontenum.golden")?, 1252, ""))?;
    table.push_str(&of("fontenum.932.txt", fontlist::generate(&bytes("fontenum.932.txt")?, 932, "_932"))?);
    table.push_str(&of("fontfam.ja-golden", fontlist::generate_families(&bytes("fontfam.ja-golden")?))?);
    let [gothic, meiryo] = ["widefont.ja-golden", "meiryow.ja-golden"].map(|name| read(&guest.join(name)));
    let [western, rest] = ["fontenumw.golden", "fontenumwrest.golden"].map(|name| read(&guest.join(name)));
    let western = fontlist::wide::joined(&western?, &rest?);
    table.push_str(&of("W の書体の列挙", fontlist::wide::generate(&[(932, "ＭＳ ゴシック", &gothic?), (932, "メイリオ", &meiryo?), (1252, "", &western)]))?);
    table.push_str(&of("fontfamw.golden", fontlist::wide::generate_families(&bytes("fontfamw.golden")?))?);
    write(out, "fontlist_table.rs", &table)
}

/// 日本語版 Windows の、ビットマップの書体・制御文字・書体のつなぎの表。`cp932` は guest/cp932.golden の中身。
fn wizard_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    emit(out, &guest.join("wiztext.ja-golden"), "raster_table.rs", wizfont::raster)?;
    emit(out, &guest.join("wiztext.ja-golden"), "control_table.rs", wizfont::controls)?;
    emit(out, &guest.join("linkdraw.ja-golden"), "linked_table.rs", |golden| wizfont::linked(golden, cp932))
}

/// 文字の表: 書体の名前・日本語のシェルのダイアログの書体。
fn letter_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("fontnames.932.txt"), "fontnames_table.rs", fontnames::generate)?;
    pair(guest, out, ["shelldlg.ja-golden", "shelllink.golden"], "shell_font_table.rs", shellfont::fonts)
}

fn main() -> Done {
    let (guest, out) = places()?;
    let (cp932, at) = (read(&guest.join("cp932.golden"))?, guest.as_path());
    fontlist_tables(at, &out)?;
    wizard_tables(at, &out, &cp932)?;
    letter_tables(at, &out)?;
    emit(&out, &guest.join("charset.golden"), "charset_table.rs", charsets::generate)?;
    pair(at, &out, ["dxfont.golden", "dxfont.ja-golden"], "measured_fonts_table.rs", dxfont::fonts)?;
    // 重なる字の三色の濃さの組は、標本の組から数える。
    write(&out, "joined_table.rs", &joined::generate()?)
}
