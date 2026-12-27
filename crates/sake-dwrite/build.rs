//! 測った出力 (guest/) から、dwrite が `include!` する表を `OUT_DIR` に作る。

#[path = "build/dwfall.rs"]
mod dwfall;

use std::path::Path;

use sake_tablegen::{Done, of, places, read, write, write_bytes};

/// DirectWrite の代わりの書体の表 (機械ごと) を全ての文字の測った出力から作る。
fn dwfall_table(guest: &Path, out: &Path) -> Done {
    let mut source = String::new();
    for (machine, extension) in [("WESTERN", "golden"), ("JAPANESE", "ja-golden")] {
        let golden = format!("dwfallmap.{extension}");
        let (table, files) = of(&golden, dwfall::generate(machine, &read(&guest.join(&golden))?))?;
        source.push_str(&table);
        for (name, bytes) in files {
            write_bytes(out, &name, &bytes)?;
        }
    }
    write(out, "dwfall_table.rs", &source)
}

fn main() -> Done {
    let (guest, out) = places()?;
    dwfall_table(&guest, &out)
}
