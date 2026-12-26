//! 測った出力 (guest/usptable.golden) から、`include!` する文字の種類と改行の種類の表 (`OUT_DIR/character_kinds_table.rs`) を作る。

#[path = "build/usptable.rs"]
mod usptable;

use sake_tablegen::{emit, places};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("usptable.golden"), "character_kinds_table.rs", usptable::generate)
}
