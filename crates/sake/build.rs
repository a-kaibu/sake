//! このビルドの識別 (`SAKE_BUILD`): ワークスペースの全ての crate のソース (`crates/*/src/` 以下、
//! `crates/*/Cargo.toml`、build script の `crates/*/build.rs` と `crates/*/build/` 以下) と、ゲストの
//! C のランタイムのソース (`guest/crt/` 以下と、それが使う `guest/kernel32.def`・`guest/sake.def`)、
//! ワークスペースの Cargo.toml・Cargo.lock (固定した依存) の SHA-256。記録は自分を録ったビルドを名乗り、
//! 別のビルドでの再生を断る。組み込んだ C のランタイムの DLL のバイト列そのものは、ランタイムの識別
//! (`trace::runtime`) が別に名乗る (ソースが同じでも道具が違えば DLL は違いうる)。
//!
//! 含めたファイルの一覧は `OUT_DIR/build-files.txt` に書く (試験が、取りこぼしが無いことを確かめる)。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) も、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。1252 の似た文字の表 (`OUT_DIR/bestfit_table.rs`、build/bestfit.rs) は guest/bestfit.golden から作る。golden も識別のハッシュに含める。GetSystemMetrics の表 (`OUT_DIR/metrics_table.rs`) と GetDeviceCaps の表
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
//! GDI+ の機械の書体の族の表 (`OUT_DIR/families_table.rs`) も guest/gdiplist.golden から、日本語版のものは guest/gdiplist.ja-golden から `OUT_DIR/families_932_table.rs` に作る (build/families.rs)。
//! GDI+ の文章の折り返しの字の種類の表 (`OUT_DIR/breaks_table.rs`) も guest/gdipbrk.golden から作る (build/breaks.rs)。
//! GDI+ の行を区切る文字の種類の表 (`OUT_DIR/runs_table.rs`) は guest/gdiprun.golden から作る (build/runs.rs)。
//! GDI+ の文字の濃さの表 (`OUT_DIR/shading_table.rs`) はコントラストから計算する (build/shading.rs)。重なる字の三色の濃さの組の表 (`OUT_DIR/joined_table.rs`) は標本の組から数える (build/joined.rs)。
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
//!
//! ハッシュの形: パスの順 (バイト列の順) に、ワークスペースからの相対パス、0、内容の長さ
//! (u64 の little endian)、内容。

#[path = "build/emit.rs"]
mod emit;
#[path = "build/exports.rs"]
mod exports;
#[path = "build/fontlist.rs"]
mod fontlist;
#[path = "build/fontnames.rs"]
mod fontnames;
#[path = "build/literal.rs"]
mod literal;
#[path = "build/bestfit.rs"]
mod bestfit;
#[path = "build/breaks.rs"]
mod breaks;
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
#[path = "build/families.rs"]
mod families;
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
#[path = "build/runs.rs"]
mod runs;
#[path = "build/joined.rs"]
mod joined;
#[path = "build/shading.rs"]
mod shading;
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

use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

/// golden `golden` を `generate` で表にして `OUT_DIR/<name>` に書き、golden が変われば作り直すよう cargo に伝える。
fn emit(out: &Path, golden: &Path, name: &str, generate: impl Fn(&str) -> Result<String, String>) -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", golden.display());
    let table = generate(&fs::read_to_string(golden)?).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join(name), literal::readable(&table))?;
    Ok(())
}

/// DirectWrite の書体の集まりの表を、機械ごとの、二つの方式の、更新を確かめる前と後の出力から、レイアウトの表 ([`dwfall_table`]) と一緒に書き、読んだ golden のパスを返す。
fn dwfonts_table(guest: &Path, out: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut texts = dwfonts::MACHINES.map(|_| [const { String::new() }; 4]);
    let mut goldens = Vec::new();
    for (machine, texts) in dwfonts::MACHINES.iter().zip(&mut texts) {
        for (name, text) in ["dwfonts", "dwfresh", "dwtypo", "dwtypofresh"].iter().zip(texts) {
            let golden = guest.join(format!("{name}.{}", machine.extension));
            println!("cargo:rerun-if-changed={}", golden.display());
            *text = fs::read_to_string(&golden)?;
            goldens.push(golden);
        }
    }
    fs::write(out.join("dwfonts_table.rs"), literal::readable(&dwfonts::generate(&texts)?))?;
    goldens.extend(dwfall_table(guest, out)?);
    Ok(goldens)
}

/// DirectWrite の代わりの書体の表 (機械ごと) と両端揃えの広がり方の表を全ての文字の測った出力から、行分割と合成と用字系の表を Unicode のデータから作り、読んだ出力の並びを返す。
fn dwfall_table(guest: &Path, out: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let (mut source, mut goldens) = (String::new(), Vec::new());
    for machine in &dwfonts::MACHINES {
        let golden = guest.join(format!("dwfallmap.{}", machine.extension));
        println!("cargo:rerun-if-changed={}", golden.display());
        let (table, files) = dwfall::generate(machine.name, &fs::read_to_string(&golden)?).map_err(|error| format!("{}: {error}", golden.display()))?;
        source.push_str(&table);
        for (name, bytes) in files {
            fs::write(out.join(name), bytes)?;
        }
        goldens.push(golden);
    }
    fs::write(out.join("dwfall_table.rs"), literal::readable(&source))?;
    for machine in &dwfonts::MACHINES {
        let golden = guest.join(format!("dwjustset.{}", machine.extension));
        println!("cargo:rerun-if-changed={}", golden.display());
        let stretches = stretch::generate(&fs::read_to_string(&golden)?).map_err(|error| format!("{}: {error}", golden.display()))?;
        fs::write(out.join(format!("dwstretch_{}.bin", machine.name)), stretches)?;
        goldens.push(golden);
    }
    let linebreak = guest.join("ucd/LineBreak.txt");
    emit(out, &linebreak, "linebreak_table.rs", linebreak::generate)?;
    goldens.push(linebreak);
    let pairs = guest.join("ucd/Compositions.txt");
    println!("cargo:rerun-if-changed={}", pairs.display());
    fs::write(out.join("dwcompositions.bin"), compositions::generate(&fs::read_to_string(&pairs)?)?)?;
    goldens.push(pairs);
    let systems = guest.join("ucd/Scripts.txt");
    println!("cargo:rerun-if-changed={}", systems.display());
    fs::write(out.join("dwscripts.bin"), scripts::generate(&fs::read_to_string(&systems)?)?)?;
    goldens.push(systems);
    Ok(goldens)
}

/// export の名前の表を guest/exports*.golden の全てから、序数の表を guest/ordinals.golden から書き、それらの golden のパスを返す。
fn exports_table(guest: &Path, out: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut goldens = exports::goldens(guest)?;
    let mut text = String::new();
    for golden in &goldens {
        println!("cargo:rerun-if-changed={}", golden.display());
        text.push_str(&fs::read_to_string(golden)?);
    }
    let table = exports::generate(&text).map_err(|error| format!("{}/exports*.golden: {error}", guest.display()))?;
    fs::write(out.join("exports_table.rs"), literal::readable(&table))?;
    let ordinals = guest.join("ordinals.golden");
    let table = exports::generate_ordinals(&fs::read_to_string(&ordinals)?).map_err(|error| format!("{}: {error}", ordinals.display()))?;
    fs::write(out.join("ordinals_table.rs"), literal::readable(&table))?;
    goldens.push(ordinals);
    Ok(goldens)
}

/// 並べ方の重みの表を guest/sortkey.golden (ASCII)・guest/sortkeyja.ja-golden (日本語の 2 バイトの文字)・guest/lonebyte.ja-golden
/// (932 の一つだけのバイト)・guest/sortkey932.txt (932 の主の重み) から書き、四つのパスを返す。
fn sortkey_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 4], Box<dyn Error>> {
    let ascii = guest.join("sortkey.golden");
    emit(out, &ascii, "sortkey_table.rs", sortkey::generate)?;
    let japanese = guest.join("sortkeyja.ja-golden");
    emit(out, &japanese, "sortkey_japanese_table.rs", sortkey::japanese)?;
    let lone = guest.join("lonebyte.ja-golden");
    emit(out, &lone, "sortkey_lone_table.rs", sortkey::lone)?;
    let primaries = guest.join("sortkey932.txt");
    emit(out, &primaries, "sortkey932_table.rs", sortkey::generate_932)?;
    Ok([ascii, japanese, lone, primaries])
}

/// 部分文字列を探す関数の比べ方の表を、英語版の guest/strfold0.golden から strfold7.golden・strsame.golden・strkind.golden と、
/// 日本語版の guest/strfoldja.txt・strsameja.txt・strkindja.txt から書き、読んだファイルのパスを返す。
fn fold_tables(guest: &Path, out: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files: Vec<PathBuf> = (0..8).map(|part| guest.join(format!("strfold{part}.golden"))).collect();
    let folded = files.iter().map(fs::read_to_string).collect::<Result<String, _>>()?;
    let others = ["strsame.golden", "strkind.golden", "strfoldja.txt", "strsameja.txt", "strkindja.txt"].map(|name| guest.join(name));
    let [same, kinds, folded_ja, same_ja, kinds_ja] = others.each_ref().map(fs::read_to_string);
    let western = fold::Measured { folded: &folded, same: &same?, kinds: &kinds? };
    let japanese = fold::Measured { folded: &folded_ja?, same: &same_ja?, kinds: &kinds_ja? };
    let table = fold::generate(western, japanese).map_err(|error| format!("guest/strfold*・strsame*・strkind*: {error}"))?;
    fs::write(out.join("fold_table.rs"), literal::readable(&table))?;
    files.extend(others);
    Ok(files)
}

/// メニューの書体の表を guest/menu.golden (1252)・guest/menu.ja-golden と guest/menuchars.ja-golden (932)・guest/menu.rc から作る。
/// `cp932` は guest/cp932.golden の中身。返すのは読んだファイル。
fn menu_tables(guest: &Path, out: &Path, cp932: &str) -> Result<[PathBuf; 7], Box<dyn std::error::Error>> {
    let paths = ["menu.golden", "menu.ja-golden", "menuchars.ja-golden", "menupairs.golden", "menupairs.ja-golden", "menukanji.txt", "menu.rc"].map(|name| guest.join(name));
    let [western, japanese, japanese_chars, western_pairs, japanese_pairs, kanji, rc] = paths.each_ref().map(fs::read_to_string);
    let sources = menu::Sources { western: &western?, japanese: &japanese?, japanese_chars: &japanese_chars?, western_pairs: &western_pairs?, japanese_pairs: &japanese_pairs?, kanji: &kanji?, rc: &rc? };
    let table = menu::generate(&sources, &cp932::decoded(cp932)?).map_err(|error| format!("メニューの書体: {error}"))?;
    fs::write(out.join("menu_table.rs"), literal::readable(&table))?;
    Ok(paths)
}

/// guest の二つの golden `names` を `generate` で一つの表にして `OUT_DIR/<name>` に書き、二つの golden のパスを返す。
fn pair_table(guest: &Path, out: &Path, names: [&str; 2], name: &str, generate: fn(&str, &str) -> Result<String, String>) -> Result<[PathBuf; 2], Box<dyn Error>> {
    let paths = names.map(|name| guest.join(name));
    for golden in &paths {
        println!("cargo:rerun-if-changed={}", golden.display());
    }
    let [first, second] = paths.each_ref().map(fs::read_to_string);
    let table = generate(&first?, &second?).map_err(|error| format!("{names:?}: {error}"))?;
    fs::write(out.join(name), literal::readable(&table))?;
    Ok(paths)
}

/// GDI+ の表を `OUT_DIR` に書き、読んだファイルを返す。
fn gdiplus_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 3], Box<dyn Error>> {
    let gdipbrk = guest.join("gdipbrk.golden");
    emit(out, &gdipbrk, "breaks_table.rs", breaks::generate)?;
    let gdiprun = guest.join("gdiprun.golden");
    emit(out, &gdiprun, "runs_table.rs", runs::generate)?;
    let gdiplist_932 = guest.join("gdiplist.ja-golden");
    emit(out, &gdiplist_932, "families_932_table.rs", |golden| families::generate(golden, &families::JAPANESE))?;
    fs::write(out.join("shading_table.rs"), literal::readable(&shading::generate()?))?;
    fs::write(out.join("joined_table.rs"), literal::readable(&joined::generate()?))?;
    Ok([gdipbrk, gdiprun, gdiplist_932])
}

/// 書体の列挙の表を guest/fontenum.golden (1252)・guest/fontenum.932.txt (932)・guest/fontfam.ja-golden (932 の家族の列挙)・guest/widefont.ja-golden と guest/meiryow.ja-golden (932 の W の列挙)・guest/fontfamw.golden (1252 の W の家族の列挙) から
/// `OUT_DIR/fontlist_table.rs` に書き、読んだ六つのファイルを返す。
fn fontlist_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 6], Box<dyn Error>> {
    let fontenum = guest.join("fontenum.golden");
    let mut table = fontlist::generate(&fs::read(&fontenum)?, 1252, "").map_err(|error| format!("{}: {error}", fontenum.display()))?;
    let fontenum_932 = guest.join("fontenum.932.txt");
    table.push_str(&fontlist::generate(&fs::read(&fontenum_932)?, 932, "_932").map_err(|error| format!("{}: {error}", fontenum_932.display()))?);
    let fontfam = guest.join("fontfam.ja-golden");
    table.push_str(&fontlist::generate_families(&fs::read(&fontfam)?).map_err(|error| format!("{}: {error}", fontfam.display()))?);
    let wide = [("ＭＳ ゴシック", "widefont.ja-golden"), ("メイリオ", "meiryow.ja-golden")].map(|(face, golden)| (face, guest.join(golden)));
    let [(gothic, widefont), (meiryo, meiryow)] = &wide;
    let (gothic_walks, meiryo_walks) = (fs::read_to_string(widefont)?, fs::read_to_string(meiryow)?);
    table.push_str(&fontlist::wide::generate(&[(gothic, &gothic_walks), (meiryo, &meiryo_walks)]).map_err(|error| format!("W の書体の列挙: {error}"))?);
    let fontfamw = guest.join("fontfamw.golden");
    table.push_str(&fontlist::wide::generate_families(&fs::read(&fontfamw)?).map_err(|error| format!("{}: {error}", fontfamw.display()))?);
    fs::write(out.join("fontlist_table.rs"), literal::readable(&table))?;
    let [(_, widefont), (_, meiryow)] = wide;
    Ok([fontenum, fontenum_932, fontfam, widefont, meiryow, fontfamw])
}

/// 文字の種類の表とフォントごとの測った値を guest/dxfont.golden (1252) と guest/dxfont.ja-golden (932) から書き、二つの golden のパスを返す。
fn dxfont_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 2], Box<dyn Error>> {
    let western = guest.join("dxfont.golden");
    emit(out, &western, "scripts_table.rs", dxfont::scripts)?;
    let japanese = guest.join("dxfont.ja-golden");
    println!("cargo:rerun-if-changed={}", japanese.display());
    let table = dxfont::fonts(&fs::read_to_string(&western)?, &fs::read_to_string(&japanese)?).map_err(|error| format!("{}: {error}", western.display()))?;
    fs::write(out.join("measured_fonts_table.rs"), literal::readable(&table))?;
    Ok([western, japanese])
}

/// SystemParametersInfoA の表を guest/spi.golden と、最初の呼び出しの golden ([`spi::FIRST_ACTIONS`]) から `OUT_DIR/spi_table.rs` に書く。
fn spi_table(guest: &Path, out: &Path, parameters: &Path) -> Result<(), Box<dyn Error>> {
    let mut first_goldens = Vec::new();
    for (action, name) in spi::FIRST_ACTIONS {
        first_goldens.push((action, fs::read_to_string(guest.join(format!("{name}.golden")))?));
    }
    let table = spi::system_parameters(&fs::read_to_string(parameters)?, &first_goldens).map_err(|error| format!("{}: {error}", parameters.display()))?;
    fs::write(out.join("spi_table.rs"), literal::readable(&table))?;
    Ok(())
}

/// GetSystemMetrics の値の表。読んだ値の記録を返す。
fn metrics_table(guest: &Path, out: &Path) -> Result<[PathBuf; 2], Box<dyn Error>> {
    let metrics = guest.join("metrics.golden");
    let first = guest.join("metricfirst.golden");
    let every = guest.join("oncemetricall.golden");
    let table = indexed::metrics(&fs::read_to_string(&metrics)?, &fs::read_to_string(&first)?, &fs::read_to_string(&every)?).map_err(|error| format!("{}: {error}", metrics.display()))?;
    fs::write(out.join("metrics_table.rs"), literal::readable(&table))?;
    Ok([metrics, first])
}

/// 地域の名前・並べ方の違う地域・既定の地域・番号・別の書き方・OEM の大文字の表を作り、読んだ goldens を返す。
fn locale_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 6], Box<dyn Error>> {
    let localesex = guest.join("localesex.golden");
    emit(out, &localesex, "locale_names_table.rs", localenames::generate)?;
    let localealt = guest.join("localealt.golden");
    emit(out, &localealt, "locale_alternates_table.rs", localenames::alternates)?;
    let localedef = guest.join("localedef.golden");
    emit(out, &localedef, "locale_defaults_table.rs", localenames::defaults)?;
    let numbered = guest.join("localetab.golden");
    emit(out, &numbered, "locale_ids_table.rs", localeids::generate)?;
    let ids = guest.join("localeids.golden");
    emit(out, &ids, "oem_upper_table.rs", localeids::oem_upper)?;
    let numbers = fs::read_to_string(&numbered)?;
    let forms = guest.join("localeform.golden");
    emit(out, &forms, "locale_alias_table.rs", |golden| localeids::aliases(golden, &numbers))?;
    Ok([localesex, localealt, localedef, numbered, ids, forms])
}

/// 書体のつなぎの表を guest/linkdraw.ja-golden とコードページの golden `measured` から書き、golden のパスを返す。
fn linked_table(guest: &Path, out: &Path, measured: &str) -> Result<PathBuf, Box<dyn Error>> {
    let golden = guest.join("linkdraw.ja-golden");
    println!("cargo:rerun-if-changed={}", golden.display());
    let linked = wizfont::linked(&fs::read_to_string(&golden)?, measured).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join("linked_table.rs"), literal::readable(&linked))?;
    Ok(golden)
}

/// 読んだファイル `files` の (`root` からの名前, パス) の一覧を名前の順に返し、中身の印 (環境変数 `SAKE_BUILD`) と一覧 (`OUT_DIR/build-files.txt`) を書く。
fn stamp(root: &Path, out: &Path, files: Vec<PathBuf>) -> Result<Vec<(String, PathBuf)>, Box<dyn Error>> {
    let mut named = Vec::with_capacity(files.len());
    for path in files {
        let relative = path.strip_prefix(root)?.to_str().ok_or("UTF-8 でないパス")?.replace('\\', "/");
        named.push((relative, path));
    }
    named.sort();
    let mut hash = Sha256::new();
    for (relative, path) in &named {
        let bytes = fs::read(path)?;
        hash.update(relative.as_bytes());
        hash.update([0]);
        hash.update(u64::try_from(bytes.len())?.to_le_bytes());
        hash.update(&bytes);
    }
    let hex: String = hash.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    println!("cargo:rustc-env=SAKE_BUILD={hex}");
    let listed: String = named.iter().flat_map(|(relative, _)| [relative.as_str(), "\n"]).collect();
    fs::write(out.join("build-files.txt"), listed)?;
    Ok(named)
}

/// Direct3D 9 の能力の表と、状態のブロックの覚える番号の表。読んだ golden を返す
fn d3d9_tables(guest: &Path, out: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let blocks = guest.join("d3d9block.golden");
    emit(out, &blocks, "d3d9_blocks.rs", d3d9::state_blocks)?;
    let mut files = vec![blocks];
    files.extend(pair_table(guest, out, ["d3d9caps.golden", "d3d9init.golden"], "d3d9_table.rs", d3d9::generate)?);
    Ok(files)
}

/// 文字の置き換え・中間調のパレット・文字セットの組・書体の名前の表を書く。
fn letter_tables(guest: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    emit(out, &guest.join("halftone.golden"), "halftone_table.rs", halftone::generate)?;
    emit(out, &guest.join("charset.golden"), "charset_table.rs", charsets::generate)?;
    emit(out, &guest.join("fontnames.932.txt"), "fontnames_table.rs", fontnames::generate)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let root = manifest.parent().and_then(Path::parent).ok_or("ワークスペースの根が無い")?;
    let crates = root.join("crates");
    let golden = root.join("guest/cp932.golden");
    let measured = fs::read_to_string(&golden)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let table = cp932::generate(&measured).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join("cp932_table.rs"), literal::readable(&table))?;
    let pages = cp932::pages(&measured).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join("pages_table.rs"), literal::readable(&pages))?;
    let guest = root.join("guest");
    let [metrics, first] = metrics_table(&guest, &out)?;
    let devcaps = guest.join("devcaps.golden");
    let dibcaps = guest.join("dibcaps.golden");
    let table = indexed::device_caps(&fs::read_to_string(&devcaps)?, &fs::read_to_string(&dibcaps)?).map_err(|error| format!("{}: {error}", devcaps.display()))?;
    fs::write(out.join("devcaps_table.rs"), literal::readable(&table))?;
    let palette = guest.join("palette.golden");
    emit(&out, &palette, "palette_table.rs", indexed::default_palette)?;
    letter_tables(&guest, &out)?;
    let stock = guest.join("stock.golden");
    emit(&out, &stock, "stock_table.rs", indexed::stock_objects)?;
    let icons = guest.join("icons.golden");
    emit(&out, &icons, "icons_table.rs", indexed::system_icons)?;
    let parameters = guest.join("spi.golden");
    spi_table(&guest, &out, &parameters)?;
    let ctype = guest.join("ctype.golden");
    let casemap = guest.join("casemap.golden");
    let table = ctype::generate(&fs::read_to_string(&ctype)?, &fs::read_to_string(&casemap)?).map_err(|error| format!("{}: {error}", ctype.display()))?;
    fs::write(out.join("ctype_table.rs"), literal::readable(&table))?;
    let exports_goldens = exports_table(&guest, &out)?;
    let oemchar = guest.join("oemchar.golden");
    emit(&out, &oemchar, "oem_table.rs", oem::generate)?;
    let dcstate = guest.join("dcstate.golden");
    emit(&out, &dcstate, "syscolor_table.rs", indexed::system_colors)?;
    let [fontenum, fontenum_932, fontfam, widefont, meiryow, fontfamw] = fontlist_tables(&guest, &out)?;
    let gdiplist = guest.join("gdiplist.golden");
    emit(&out, &gdiplist, "families_table.rs", |golden| families::generate(golden, &families::WESTERN))?;
    let menu_files = menu_tables(&guest, &out, &measured)?;
    let dwfonts = dwfonts_table(&guest, &out)?;
    let mixer_golden = guest.join("mixer.golden");
    emit(&out, &mixer_golden, "mixer_table.rs", mixer::generate)?;
    let wizfont_golden = guest.join("wizfont.ja-golden");
    emit(&out, &wizfont_golden, "checkboxes_table.rs", wizfont::check_boxes)?;
    let wiztext_golden = guest.join("wiztext.ja-golden");
    emit(&out, &wiztext_golden, "raster_table.rs", wizfont::raster)?;
    emit(&out, &wiztext_golden, "control_table.rs", wizfont::controls)?;
    let linkdraw_golden = linked_table(&guest, &out, &measured)?;
    let dxsound = guest.join("dxsound.golden");
    emit(&out, &dxsound, "acm_table.rs", acm::generate)?;
    let dxfont = dxfont_tables(&guest, &out)?;
    let shell_font = pair_table(&guest, &out, ["shelldlg.ja-golden", "shelllink.golden"], "shell_font_table.rs", shellfont::fonts)?;
    let d3d8state = guest.join("d3d8state.golden");
    emit(&out, &d3d8state, "d3d8_state.rs", d3d8::generate_state)?;
    let d3d9state = guest.join("d3d9state.golden");
    emit(&out, &d3d9state, "d3d9_state.rs", d3d9::states)?;
    let mut files = vec![wizfont_golden, wiztext_golden, linkdraw_golden, d3d8state, d3d9state, dxsound, root.join("Cargo.toml"), root.join("Cargo.lock"), golden, metrics, first, devcaps, dibcaps, palette, stock, icons, ctype, casemap, oemchar, mixer_golden, dcstate, fontenum, fontenum_932, fontfam, widefont, meiryow, fontfamw, gdiplist, parameters, guest.join("kernel32.def"), guest.join("sake.def"), guest.join("bestfit.golden")];
    files.extend(menu_files);
    files.extend(keyboard_tables(&guest, &out)?);
    files.extend(locale_tables(&guest, &out)?);
    files.extend(exports_goldens);
    files.extend(dwfonts);
    files.extend(dxfont);
    files.extend(sortkey_tables(&guest, &out)?);
    files.extend(pair_table(&guest, &out, ["wicinfo.golden", "wiccomponents.golden"], "wic_table.rs", wic::components)?);
    files.extend(shell_font);
    files.extend(fold_tables(&guest, &out)?);
    files.extend(pair_table(&guest, &out, ["d3d8caps.golden", "d3d8init.golden"], "d3d8_table.rs", d3d8::generate)?);
    files.extend(d3d9_tables(&guest, &out)?);
    files.extend(spi::FIRST_ACTIONS.map(|(_, name)| guest.join(format!("{name}.golden"))));
    files.extend(gdiplus_tables(&guest, &out)?);
    walk(&guest.join("crt"), &mut files)?;
    for entry in fs::read_dir(&crates)? {
        let dir = entry?.path();
        if !dir.is_dir() {
            continue;
        }
        files.push(dir.join("Cargo.toml"));
        if dir.join("build.rs").is_file() {
            files.push(dir.join("build.rs"));
        }
        walk(&dir.join("src"), &mut files)?;
        walk(&dir.join("build"), &mut files)?;
    }
    let named = stamp(root, &out, files)?;
    // 読んだファイルが変われば作り直す (ディレクトリは足したファイルも見る)。
    for dir in [&crates, &guest.join("crt")] {
        println!("cargo:rerun-if-changed={}", dir.display());
    }
    for (_, path) in &named {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    Ok(())
}

/// 鍵盤と一文字ずつの表 (アクセスキーの設定・キーの名前・コードページごとの文字)。
fn keyboard_tables(guest: &Path, out: &Path) -> Result<[PathBuf; 3], Box<dyn Error>> {
    let files = ["dxutwin.golden", "keynames.golden", "charpages.golden"].map(|name| guest.join(name));
    let [dxutwin, keynames, charpages] = &files;
    emit(out, dxutwin, "access_keys_table.rs", spi::access_keys)?;
    emit(out, keynames, "keys_table.rs", keys::generate)?;
    emit(out, charpages, "charpages_table.rs", charpages::generate)?;
    Ok(files)
}

/// `dir` 以下の全てのファイル (無ければ何もしない)。
fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() { walk(&path, files)? } else { files.push(path) }
    }
    Ok(())
}
