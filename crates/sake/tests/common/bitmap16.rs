//! 16 ビットのプログラムが描く先の、単色の小さなビットマップ。

use sake_testkit::ne::{Program, Word};

/// 16x16 の単色のビットマップを作って位置 `bitmap` に残し、位置 `dc` のメモリの DC に選ぶところまでのプログラム。
pub fn select_small_bitmap(program: &mut Program, dc: u16, bitmap: u16) {
    for side in [16, 16, 1, 1] {
        program.push(side);
    }
    program.push_long(0);
    program.call("GDI", "CREATEBITMAP");
    program.store(Word::Ax, bitmap);
    program.push_at(dc);
    program.push_at(bitmap);
    program.call("GDI", "SELECTOBJECT");
}
