//! 測った出力 (guest/dxsound.golden) から、音の圧縮の駆動部の表 (`OUT_DIR/acm_table.rs`) を作る (build/acm.rs)。

#[path = "build/acm.rs"]
mod acm;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = sake_tablegen::places()?;
    sake_tablegen::emit(&out, &guest.join("dxsound.golden"), "acm_table.rs", acm::generate)
}
