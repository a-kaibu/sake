//! 測った出力 (guest/) から、user32 が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。

#[path = "build/caption.rs"]
mod caption;
#[path = "build/charpages.rs"]
mod charpages;
#[path = "build/checkboxes.rs"]
mod checkboxes;
#[path = "build/firstcalls.rs"]
mod firstcalls;
#[path = "build/indexed.rs"]
mod indexed;
#[path = "build/menu.rs"]
mod menu;
#[path = "build/oem.rs"]
mod oem;
#[path = "build/spi.rs"]
mod spi;

use std::path::Path;

use sake_tablegen::{Done, decoded, emit, of, places, read, write};

/// メニューの書体の表 (1252 と 932)。`cp932` は guest/cp932.golden の中身。
fn menu_tables(guest: &Path, out: &Path, cp932: &str) -> Done {
    let [western, japanese, japanese_chars, western_pairs, japanese_pairs, kanji, rc, western_symbols, japanese_symbols] = ["menu.golden", "menu.ja-golden", "menuchars.ja-golden", "menupairs.golden", "menupairs.ja-golden", "menukanji.txt", "menu.rc", "menusym.golden", "menusym.ja-golden"].map(|name| read(&guest.join(name)));
    let sources = menu::Sources { western: &western?, japanese: &japanese?, japanese_chars: &japanese_chars?, western_pairs: &western_pairs?, japanese_pairs: &japanese_pairs?, kanji: &kanji?, rc: &rc?, western_symbols: &western_symbols?, japanese_symbols: &japanese_symbols? };
    write(out, "menu_table.rs", &of("メニューの書体", menu::generate(&sources, &decoded(cp932)?))?)
}

/// SystemParametersInfoA の表 (最初の呼び出しの golden は [`spi::FIRST_ACTIONS`]) と、アクセスキーの設定の表。
fn spi_tables(guest: &Path, out: &Path) -> Done {
    let mut firsts = Vec::new();
    for (action, name) in spi::FIRST_ACTIONS {
        firsts.push((action, read(&guest.join(format!("{name}.golden")))?));
    }
    let narrow = read(&guest.join("spi.golden"))?;
    let mut table = of("spi.golden", spi::system_parameters(&narrow, &firsts))?;
    table.push_str(&of("spiw.golden", spi::wide_parameters(&narrow, &read(&guest.join("spiw.golden"))?))?);
    write(out, "spi_table.rs", &table)?;
    emit(out, &guest.join("dxutwin.golden"), "access_keys_table.rs", spi::access_keys)
}

/// 番号で引く表: GetSystemMetrics・GetSysColor・システムのアイコン。
fn indexed_tables(guest: &Path, out: &Path) -> Done {
    let [metrics, first, every] = ["metrics.golden", "metricfirst.golden", "oncemetricall.golden"].map(|name| read(&guest.join(name)));
    write(out, "metrics_table.rs", &of("metrics.golden", indexed::metrics(&metrics?, &first?, &every?))?)?;
    emit(out, &guest.join("icons.golden"), "icons_table.rs", indexed::system_icons)?;
    emit(out, &guest.join("dcstate.golden"), "syscolor_table.rs", indexed::system_colors)
}

fn main() -> Done {
    let (guest, out) = places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    emit(out, &guest.join("oemchar.golden"), "oem_table.rs", oem::generate)?;
    emit(out, &guest.join("charpages.golden"), "charpages_table.rs", charpages::generate)?;
    emit(out, &guest.join("wizfont.ja-golden"), "checkboxes_table.rs", checkboxes::check_boxes)?;
    emit(out, &guest.join("oembmp.golden"), "caption_table.rs", caption::caption_buttons)?;
    menu_tables(guest, out, &read(&guest.join("cp932.golden"))?)?;
    indexed_tables(guest, out)?;
    spi_tables(guest, out)
}
