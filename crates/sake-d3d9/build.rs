//! 測った出力 (guest/) から、d3d8 と d3d9 が `include!` する、能力・初めの状態・状態のブロックの覚える番号の表を `OUT_DIR` に作る。

#[path = "build/d3d8.rs"]
mod d3d8;
#[path = "build/d3d9.rs"]
mod d3d9;

use sake_tablegen::{Done, emit, pair, places};

fn main() -> Done {
    let (guest, out) = places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    emit(out, &guest.join("d3d8state.golden"), "d3d8_state.rs", d3d8::generate_state)?;
    pair(guest, out, ["d3d8caps.golden", "d3d8init.golden"], "d3d8_table.rs", d3d8::generate)?;
    emit(out, &guest.join("d3d9state.golden"), "d3d9_state.rs", d3d9::states)?;
    emit(out, &guest.join("d3d9block.golden"), "d3d9_blocks.rs", d3d9::state_blocks)?;
    pair(guest, out, ["d3d9caps.golden", "d3d9init.golden"], "d3d9_table.rs", d3d9::generate)
}
