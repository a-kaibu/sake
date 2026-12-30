//! 測った出力 (guest/) から、gdiplus が `include!` する機械の書体の族の表と、文字の濃さの表を `OUT_DIR` に作る。
//!
//! `families_table.rs` は guest/gdiplist.golden から、日本語版の `families_932_table.rs` は guest/gdiplist.ja-golden から作る。

#[path = "build/families.rs"]
mod families;
#[path = "build/shading.rs"]
mod shading;

use sake_tablegen::{emit, places, write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    write(&out, "shading_table.rs", &shading::generate()?)?;
    emit(&out, &guest.join("gdiplist.golden"), "families_table.rs", |golden| families::generate(golden, &families::WESTERN))?;
    emit(&out, &guest.join("gdiplist.ja-golden"), "families_932_table.rs", |golden| families::generate(golden, &families::JAPANESE))
}
