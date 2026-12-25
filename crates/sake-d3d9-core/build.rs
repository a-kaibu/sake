//! 測った出力 (guest/) から、`include!` する初めの状態と、状態のブロックの覚える番号の表を `OUT_DIR` に作る。

#[path = "build/d3d8.rs"]
mod d3d8;
#[path = "build/d3d9.rs"]
mod d3d9;

use sake_tablegen::{Done, emit, places};

fn main() -> Done {
    let (guest, out) = places()?;
    emit(&out, &guest.join("d3d8state.golden"), "d3d8_state.rs", d3d8::generate_state)?;
    emit(&out, &guest.join("d3d9state.golden"), "d3d9_state.rs", d3d9::states)?;
    emit(&out, &guest.join("d3d9block.golden"), "d3d9_blocks.rs", d3d9::state_blocks)
}
