//! 測った出力 (guest/) から、d3d8 と d3d9 が `include!` する、能力・装置の旗ごとの違いの表を `OUT_DIR` に作る。

#[path = "build/d3d8.rs"]
mod d3d8;
#[path = "build/d3d9.rs"]
mod d3d9;

use sake_tablegen::{Done, pair, places};

fn main() -> Done {
    let (guest, out) = places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    pair(guest, out, ["d3d8caps.golden", "d3d8init.golden"], "d3d8_table.rs", d3d8::generate)?;
    pair(guest, out, ["d3d9caps.golden", "d3d9init.golden"], "d3d9_table.rs", d3d9::generate)
}
