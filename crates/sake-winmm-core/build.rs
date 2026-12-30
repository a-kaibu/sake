//! 測った出力 (guest/mixer.golden) から、ミキサーの能力・線・コントロールの表 (`OUT_DIR/mixer_table.rs`) を作る。

#[path = "build/mixer.rs"]
mod mixer;

use sake_tablegen::{emit, places};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    emit(&out, &guest.join("mixer.golden"), "mixer_table.rs", mixer::generate)
}
