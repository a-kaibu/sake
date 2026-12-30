//! gdiplus が `include!` する文字の濃さの表 (`shading_table.rs`) を、コントラストから計算して `OUT_DIR` に作る。

#[path = "build/shading.rs"]
mod shading;

use sake_tablegen::{places, write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (_, out) = places()?;
    write(&out, "shading_table.rs", &shading::generate()?)
}
