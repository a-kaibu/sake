//! 測った出力 (guest/) から、`include!` する表を `OUT_DIR` に作る。
//!
//! 文章の折り返しの字の種類の表 (`breaks_table.rs`) は guest/gdipbrk.golden から、行を区切る文字の種類の表 (`runs_table.rs`) は guest/gdiprun.golden から作る。

#[path = "build/breaks.rs"]
mod breaks;
#[path = "build/runs.rs"]
mod runs;

use sake_tablegen::{emit, places};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("gdipbrk.golden"), "breaks_table.rs", breaks::generate)?;
    emit(&out, &guest.join("gdiprun.golden"), "runs_table.rs", runs::generate)?;
    Ok(())
}
