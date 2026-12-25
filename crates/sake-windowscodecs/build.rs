//! 測った出力 (guest/wicinfo.golden と guest/wiccomponents.golden) から、windowscodecs の部品の表 (`OUT_DIR/wic_table.rs`) を作る (build/wic.rs)。

#[path = "build/wic.rs"]
mod wic;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = sake_tablegen::places()?;
    sake_tablegen::pair(&guest, &out, ["wicinfo.golden", "wiccomponents.golden"], "wic_table.rs", wic::components)
}
