//! 測った出力 (guest/) から、gdiplus が `include!` する表を `OUT_DIR` に作る。
//!
//! 機械の書体の族の表 (`families_table.rs`) は guest/gdiplist.golden から、日本語版のもの (`families_932_table.rs`) は guest/gdiplist.ja-golden から、
//! 文字の濃さの表 (`shading_table.rs`) はコントラストから計算する。

#[path = "build/families.rs"]
mod families;
#[path = "build/shading.rs"]
mod shading;

use sake_tablegen::{emit, places, write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("gdiplist.golden"), "families_table.rs", |golden| families::generate(golden, &families::WESTERN))?;
    emit(&out, &guest.join("gdiplist.ja-golden"), "families_932_table.rs", |golden| families::generate(golden, &families::JAPANESE))?;
    write(&out, "shading_table.rs", &shading::generate()?)
}
