//! 測った出力 (guest/) から、usp10 が `include!` する文字の種類の表 (`OUT_DIR/scripts_table.rs`) を作る。

#[path = "build/scripts.rs"]
mod scripts;

use sake_tablegen::{emit, places};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("dxfont.golden"), "scripts_table.rs", scripts::generate)
}
