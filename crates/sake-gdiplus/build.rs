//! 測った出力 (guest/) から、gdiplus が `include!` する表を `OUT_DIR` に作る。
//!
//! 機械の書体の族の表 (`families_table.rs`) は guest/gdiplist.golden から、日本語版のもの (`families_932_table.rs`) は guest/gdiplist.ja-golden から、
//! 文章の折り返しの字の種類の表 (`breaks_table.rs`) は guest/gdipbrk.golden から、行を区切る文字の種類の表 (`runs_table.rs`) は guest/gdiprun.golden から作る。
//! 文字の濃さの表 (`shading_table.rs`) はコントラストから計算する。

#[path = "build/breaks.rs"]
mod breaks;
#[path = "build/families.rs"]
mod families;
#[path = "build/runs.rs"]
mod runs;
#[path = "build/shading.rs"]
mod shading;

use sake_tablegen::{emit, places, write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("gdipbrk.golden"), "breaks_table.rs", breaks::generate)?;
    emit(&out, &guest.join("gdiprun.golden"), "runs_table.rs", runs::generate)?;
    emit(&out, &guest.join("gdiplist.golden"), "families_table.rs", |golden| families::generate(golden, &families::WESTERN))?;
    emit(&out, &guest.join("gdiplist.ja-golden"), "families_932_table.rs", |golden| families::generate(golden, &families::JAPANESE))?;
    write(&out, "shading_table.rs", &shading::generate()?)
}
