//! 測った出力 (guest/) から、本体が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) は、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。1252 の似た文字の表 (`OUT_DIR/bestfit_table.rs`、build/bestfit.rs) は guest/bestfit.golden から作る。GetSystemMetrics の表 (`OUT_DIR/metrics_table.rs`) と GetDeviceCaps の表
//! (`OUT_DIR/devcaps_table.rs`) と標準のパレット (`OUT_DIR/palette_table.rs`) と中間調のパレット (`OUT_DIR/halftone_table.rs`、build/halftone.rs) と文字セットの組 (`OUT_DIR/charset_table.rs`、build/charsets.rs) と標準のオブジェクト (`OUT_DIR/stock_table.rs`) とシステムのアイコンとカーソル (`OUT_DIR/icons_table.rs`) も、Windows 実機の出力 guest/metrics.golden・guest/devcaps.golden (と guest/dibcaps.golden)・guest/palette.golden・guest/halftone.golden・guest/charset.golden・guest/stock.golden・guest/icons.golden から作る (build/indexed.rs)。SystemParametersInfoA の表 (`OUT_DIR/spi_table.rs`) は guest/spi.golden・guest/spifirst.golden・guest/spiwork.golden から作る (build/spi.rs)。キー操作の補助の設定の表 (`OUT_DIR/access_keys_table.rs`) は guest/dxutwin.golden から作る。
//! 文字の種類と大文字・小文字の写しの表 (`OUT_DIR/ctype_table.rs`) も guest/ctype.golden と guest/casemap.golden から作る (build/ctype.rs)。
//! Windows の DLL の export の名前の表 (`OUT_DIR/exports_table.rs`) も guest/exports*.golden から作る (build/exports.rs)。
//! ASCII の文字の並べ方の重みの表 (`OUT_DIR/sortkey_table.rs`) も guest/sortkey.golden から作り、日本語の 2 バイトの文字の重みの表
//! (`OUT_DIR/sortkey_japanese_table.rs`) は guest/sortkeyja.ja-golden から作る (build/sortkey.rs)。
//! 932 の一つだけのバイトのキーの表 (`OUT_DIR/sortkey_lone_table.rs`) は guest/lonebyte.ja-golden から作る。
//! 932 の ASCII でない文字の主の重みの表 (`OUT_DIR/sortkey932_table.rs`) は guest/sortkey932.txt (808 の日本語の Windows) から作る。
//! 部分文字列を探す関数の比べ方の表 (`OUT_DIR/fold_table.rs`) は guest/strfold0.golden から strfold7.golden・strsame.golden・strkind.golden と
//! guest/strfoldja.txt・strsameja.txt・strkindja.txt から作る (build/fold.rs)。
//! OEM と ANSI のバイトの写しの表 (`OUT_DIR/oem_table.rs`) も guest/oemchar.golden から作る (build/oem.rs)。
//! 米国の配列の走査コード・打つ仮想キー・キーの名前の表 (`OUT_DIR/keys_table.rs`) も guest/keynames.golden から作る (build/keys.rs)。
//! コードページごとの先頭のバイトの表 (`OUT_DIR/charpages_table.rs`) も guest/charpages.golden から作る (build/charpages.rs)。
//! GetSysColor の表 (`OUT_DIR/syscolor_table.rs`) も guest/dcstate.golden から作る (build/indexed.rs)。
//! 書体の列挙の表 (`OUT_DIR/fontlist_table.rs`) も guest/fontenum.golden (CI の 1252 の Windows) と guest/fontenum.932.txt
//! (932 の日本語の Windows の PC で測った出力)、家族の列挙の表は guest/fontfam.ja-golden (932 の 808 の PC)、W の列挙の表は guest/widefont.ja-golden と guest/meiryow.ja-golden (同じ PC) と guest/fontfamw.golden (CI) から作る (build/fontlist.rs)。
//! メニューの文字の幅と項目の大きさの表 (`OUT_DIR/menu_table.rs`) も guest/menu.golden・guest/menu.ja-golden・guest/menuchars.ja-golden と guest/menu.rc から作る (build/menu.rs)。
//! 系のビットマップ OBM_CHECKBOXES の表 (`OUT_DIR/checkboxes_table.rs`) も guest/wizfont.ja-golden から、ビットマップの書体の寸法の表 (`OUT_DIR/raster_table.rs`)
//! と DrawTextW の制御文字の幅の表 (`OUT_DIR/control_table.rs`) も guest/wiztext.ja-golden から作る (build/wizfont.rs)。
//! ミキサーの能力・線・コントロールの表 (`OUT_DIR/mixer_table.rs`) も guest/mixer.golden から作る (build/mixer.rs)。
//! EnumSystemLocalesEx の地域と GetLocaleInfoEx の値の表 (`OUT_DIR/locale_names_table.rs`) も guest/localesex.golden から
//! 作る (build/localenames.rs)。
//! 地域の番号と名前の表 (`OUT_DIR/locale_ids_table.rs`) は guest/localetab.golden から、8.3 の名前の OEM の大文字の表
//! (`OUT_DIR/oem_upper_table.rs`) は guest/localeids.golden から、番号の表に無い書き方の表
//! (`OUT_DIR/locale_alias_table.rs`) は guest/localeform.golden から作る (build/localeids.rs)。
//!
//! 音の圧縮の駆動部の表 (`OUT_DIR/acm_table.rs`) は guest/dxsound.golden から作る (build/acm.rs)。
//! usp10 の文字の種類の表 (`OUT_DIR/scripts_table.rs`) と、寸法を全て測ったフォントの表 (`OUT_DIR/measured_fonts_table.rs`) も
//! guest/dxfont.golden と guest/dxfont.ja-golden から作る (build/dxfont.rs)。
//! 日本語のシェルのダイアログの書体の寸法の表 (`OUT_DIR/shell_font_table.rs`) は guest/shelldlg.ja-golden と guest/shelllink.golden から作る (build/shellfont.rs)。
//!
//! DirectWrite のシステムの書体の集まりの表 (`OUT_DIR/dwfonts_table.rs`) は guest/dwfonts・dwfresh・dwtypo・dwtypofresh の
//! .golden と .ja-golden から作る (build/dwfonts.rs)。
//! DirectWrite の代わりの書体の表 (`OUT_DIR/dwfall_table.rs`) は guest/dwfallmap.golden と .ja-golden から作る (build/dwfall.rs)。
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
#[path = "build/d3d8.rs"]
mod d3d8;
#[path = "build/d3d9.rs"]
mod d3d9;
#[path = "build/dwfall.rs"]
mod dwfall;
#[path = "build/dwfonts.rs"]
mod dwfonts;
#[path = "build/dxfont.rs"]
mod dxfont;
#[path = "build/charsets.rs"]
mod charsets;
#[path = "build/fold.rs"]
mod fold;
#[path = "build/halftone.rs"]
mod halftone;
#[path = "build/firstcalls.rs"]
mod firstcalls;
#[path = "build/indexed.rs"]
mod indexed;
#[path = "build/localeids.rs"]
mod localeids;
#[path = "build/localenames.rs"]
mod localenames;
#[path = "build/linebreak.rs"]
mod linebreak;
#[path = "build/compositions.rs"]
mod compositions;
#[path = "build/menu.rs"]
mod menu;
#[path = "build/acm.rs"]
mod acm;
#[path = "build/mixer.rs"]
mod mixer;
#[path = "build/oem.rs"]
mod oem;
#[path = "build/scripts.rs"]
mod scripts;
#[path = "build/sortkey.rs"]
mod sortkey;
#[path = "build/joined.rs"]
mod joined;
#[path = "build/spi.rs"]
mod spi;
#[path = "build/wizfont.rs"]
mod wizfont;
#[path = "build/wic.rs"]
mod wic;
#[path = "build/stretch.rs"]
mod stretch;
#[path = "build/ucd.rs"]
mod ucd;
#[path = "build/keys.rs"]
mod keys;
#[path = "build/charpages.rs"]
mod charpages;
#[path = "build/shellfont.rs"]
mod shellfont;

use std::{
    error::Error,
    fs,
    path::Path,
};

use sake_tablegen::{emit, pair, read, write};

type Done = Result<(), Box<dyn Error>>;

/// 測った出力 `golden` から作れなかった理由に、その名前を付ける。
fn of<T>(golden: &str, made: Result<T, String>) -> Result<T, String> {
    made.map_err(|error| format!("{golden}: {error}"))
}

/// DirectWrite の書体の集まりの表 (機械ごとの、二つの方式の、更新を確かめる前と後の出力から) と、レイアウトの表 ([`dwfall_table`])。
fn dwfonts_table(guest: &Path, out: &Path) -> Done {
    let mut texts = dwfonts::MACHINES.map(|_| [const { String::new() }; 4]);
    for (machine, texts) in dwfonts::MACHINES.iter().zip(&mut texts) {
        for (name, text) in ["dwfonts", "dwfresh", "dwtypo", "dwtypofresh"].iter().zip(texts) {
            *text = read(&guest.join(format!("{name}.{}", machine.extension)))?;
        }
    }
    write(out, "dwfonts_table.rs", &dwfonts::generate(&texts)?)?;
    dwfall_table(guest, out)
}

/// DirectWrite の代わりの書体の表 (機械ごと) と両端揃えの広がり方の表を全ての文字の測った出力から、行分割と合成と用字系の表を Unicode のデータから作る。
fn dwfall_table(guest: &Path, out: &Path) -> Done {
    let mut source = String::new();
    for machine in &dwfonts::MACHINES {
        let golden = format!("dwfallmap.{}", machine.extension);
        let (table, files) = of(&golden, dwfall::generate(machine.name, &read(&guest.join(&golden))?))?;
        source.push_str(&table);
        for (name, bytes) in files {
            fs::write(out.join(name), bytes)?;
        }
        let golden = format!("dwjustset.{}", machine.extension);
        let stretches = of(&golden, stretch::generate(&read(&guest.join(&golden))?))?;
        fs::write(out.join(format!("dwstretch_{}.bin", machine.name)), stretches)?;
    }
    write(out, "dwfall_table.rs", &source)?;
    emit(out, &guest.join("ucd/LineBreak.txt"), "linebreak_table.rs", linebreak::generate)?;
    fs::write(out.join("dwcompositions.bin"), compositions::generate(&read(&guest.join("ucd/Compositions.txt"))?)?)?;
    fs::write(out.join("dwscripts.bin"), scripts::generate(&read(&guest.join("ucd/Scripts.txt"))?)?)?;
    Ok(())
}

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

/// 部分文字列を探す関数の比べ方の表 (英語版と日本語版の Windows)。
fn fold_tables(guest: &Path, out: &Path) -> Done {
    let folded = (0..8).map(|part| read(&guest.join(format!("strfold{part}.golden")))).collect::<Result<String, _>>()?;
    let [same, kinds, folded_ja, same_ja, kinds_ja] = ["strsame.golden", "strkind.golden", "strfoldja.txt", "strsameja.txt", "strkindja.txt"].map(|name| read(&guest.join(name)));
    let western = fold::Measured { folded: &folded, same: &same?, kinds: &kinds? };
    let japanese = fold::Measured { folded: &folded_ja?, same: &same_ja?, kinds: &kinds_ja? };
    write(out, "fold_table.rs", &of("strfold*・strsame*・strkind*", fold::generate(western, japanese))?)
}

/// メニューの書体の表 (1252 と 932)。`cp932` は guest/cp932.golden の中身。
fn menu_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    let [western, japanese, japanese_chars, western_pairs, japanese_pairs, kanji, rc] = ["menu.golden", "menu.ja-golden", "menuchars.ja-golden", "menupairs.golden", "menupairs.ja-golden", "menukanji.txt", "menu.rc"].map(|name| read(&guest.join(name)));
    let sources = menu::Sources { western: &western?, japanese: &japanese?, japanese_chars: &japanese_chars?, western_pairs: &western_pairs?, japanese_pairs: &japanese_pairs?, kanji: &kanji?, rc: &rc? };
    write(out, "menu_table.rs", &of("メニューの書体", menu::generate(&sources, &cp932::decoded(cp932)?))?)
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

/// 文字の種類の表と、フォントごとの測った値 (1252 と 932)。
fn dxfont_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("dxfont.golden"), "scripts_table.rs", dxfont::scripts)?;
    pair(guest, out, ["dxfont.golden", "dxfont.ja-golden"], "measured_fonts_table.rs", dxfont::fonts)
}

/// SystemParametersInfoA の表 (最初の呼び出しの golden は [`spi::FIRST_ACTIONS`]) と、アクセスキーの設定の表。
fn spi_tables(guest: &Path, out: &Path) -> Done {
    let mut firsts = Vec::new();
    for (action, name) in spi::FIRST_ACTIONS {
        firsts.push((action, read(&guest.join(format!("{name}.golden")))?));
    }
    write(out, "spi_table.rs", &of("spi.golden", spi::system_parameters(&read(&guest.join("spi.golden"))?, &firsts))?)?;
    emit(out, &guest.join("dxutwin.golden"), "access_keys_table.rs", spi::access_keys)
}

/// 番号で引く表: GetSystemMetrics・GetDeviceCaps・GetSysColor・標準のパレットとオブジェクト・システムのアイコン。
fn indexed_tables(guest: &Path, out: &Path) -> Done {
    let [metrics, first, every] = ["metrics.golden", "metricfirst.golden", "oncemetricall.golden"].map(|name| read(&guest.join(name)));
    write(out, "metrics_table.rs", &of("metrics.golden", indexed::metrics(&metrics?, &first?, &every?))?)?;
    pair(guest, out, ["devcaps.golden", "dibcaps.golden"], "devcaps_table.rs", indexed::device_caps)?;
    emit(out, &guest.join("palette.golden"), "palette_table.rs", indexed::default_palette)?;
    emit(out, &guest.join("stock.golden"), "stock_table.rs", indexed::stock_objects)?;
    emit(out, &guest.join("icons.golden"), "icons_table.rs", indexed::system_icons)?;
    emit(out, &guest.join("dcstate.golden"), "syscolor_table.rs", indexed::system_colors)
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

/// Direct3D 8 と 9 の、能力・初めの状態・状態のブロックの覚える番号の表。
fn direct3d_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("d3d8state.golden"), "d3d8_state.rs", d3d8::generate_state)?;
    pair(guest, out, ["d3d8caps.golden", "d3d8init.golden"], "d3d8_table.rs", d3d8::generate)?;
    emit(out, &guest.join("d3d9state.golden"), "d3d9_state.rs", d3d9::states)?;
    emit(out, &guest.join("d3d9block.golden"), "d3d9_blocks.rs", d3d9::state_blocks)?;
    pair(guest, out, ["d3d9caps.golden", "d3d9init.golden"], "d3d9_table.rs", d3d9::generate)
}

/// 文字の表: 932 とコードページ・文字の置き換え・種類・OEM・鍵盤・文字セットの組・書体の名前。
fn letter_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    write(out, "cp932_table.rs", &of("cp932.golden", cp932::generate(cp932))?)?;
    write(out, "pages_table.rs", &of("cp932.golden", cp932::pages(cp932))?)?;
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    pair(guest, out, ["ctype.golden", "casemap.golden"], "ctype_table.rs", ctype::generate)?;
    emit(out, &guest.join("oemchar.golden"), "oem_table.rs", oem::generate)?;
    emit(out, &guest.join("keynames.golden"), "keys_table.rs", keys::generate)?;
    emit(out, &guest.join("charpages.golden"), "charpages_table.rs", charpages::generate)?;
    emit(out, &guest.join("charset.golden"), "charset_table.rs", charsets::generate)?;
    emit(out, &guest.join("fontnames.932.txt"), "fontnames_table.rs", fontnames::generate)
}

/// 日本語版 Windows の、チェックの絵・ビットマップの書体・制御文字・書体のつなぎの表。`cp932` は guest/cp932.golden の中身。
fn wizard_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    emit(out, &guest.join("wizfont.ja-golden"), "checkboxes_table.rs", wizfont::check_boxes)?;
    emit(out, &guest.join("wiztext.ja-golden"), "raster_table.rs", wizfont::raster)?;
    emit(out, &guest.join("wiztext.ja-golden"), "control_table.rs", wizfont::controls)?;
    emit(out, &guest.join("linkdraw.ja-golden"), "linked_table.rs", |golden| wizfont::linked(golden, cp932))
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    let cp932 = read(&guest.join("cp932.golden"))?;
    letter_tables(guest, out, &cp932)?;
    menu_tables(guest, out, &cp932)?;
    wizard_tables(guest, out, &cp932)?;
    indexed_tables(guest, out)?;
    spi_tables(guest, out)?;
    exports_table(guest, out)?;
    fontlist_tables(guest, out)?;
    dwfonts_table(guest, out)?;
    dxfont_tables(guest, out)?;
    sortkey_tables(guest, out)?;
    fold_tables(guest, out)?;
    locale_tables(guest, out)?;
    direct3d_tables(guest, out)?;
    emit(out, &guest.join("halftone.golden"), "halftone_table.rs", halftone::generate)?;
    emit(out, &guest.join("mixer.golden"), "mixer_table.rs", mixer::generate)?;
    emit(out, &guest.join("dxsound.golden"), "acm_table.rs", acm::generate)?;
    pair(guest, out, ["shelldlg.ja-golden", "shelllink.golden"], "shell_font_table.rs", shellfont::fonts)?;
    pair(guest, out, ["wicinfo.golden", "wiccomponents.golden"], "wic_table.rs", wic::components)?;
    write(out, "joined_table.rs", &joined::generate()?)
}
