//! 測った出力 (guest/) から、gdi32 が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//! どの表がどの出力から来るかは、下の関数の説明にある。

#[path = "build/dxfont.rs"]
mod dxfont;
#[path = "build/halftone.rs"]
mod halftone;
#[path = "build/indexed.rs"]
mod indexed;
#[path = "build/themebar.rs"]
mod themebar;

use std::path::Path;

use sake_tablegen::{Done, emit, pair, places};

/// フォントごとの測った値 (1252 と 932)。
fn dxfont_tables(guest: &Path, out: &Path) -> Done {
    pair(guest, out, ["dxfont.golden", "dxfont.ja-golden"], "measured_fonts_table.rs", dxfont::fonts)
}

/// 番号で引く表: GetDeviceCaps・標準のパレットとオブジェクト。
fn indexed_tables(guest: &Path, out: &Path) -> Done {
    pair(guest, out, ["devcaps.golden", "dibcaps.golden"], "devcaps_table.rs", indexed::device_caps)?;
    emit(out, &guest.join("palette.golden"), "palette_table.rs", indexed::default_palette)?;
    emit(out, &guest.join("stock.golden"), "stock_table.rs", indexed::stock_objects)?;
    emit(out, &guest.join("stock.ja-golden"), "stock_japanese_table.rs", indexed::japanese_stock_fonts)
}

/// 視覚スタイルの進み具合の棒の絵。
fn theme_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("themebar.ja-golden"), "theme_light_table.rs", themebar::light)?;
    emit(out, &guest.join("wizrange.ja-golden"), "theme_pulse_table.rs", themebar::pulse)
}

fn main() -> Done {
    let (guest, out) = places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    theme_tables(guest, out)?;
    indexed_tables(guest, out)?;
    dxfont_tables(guest, out)?;
    emit(out, &guest.join("halftone.golden"), "halftone_table.rs", halftone::generate)
}
