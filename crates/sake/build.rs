//! 測った出力 (guest/) から、本体が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//!
//! Windows の DLL の export の名前の表 (`OUT_DIR/exports_table.rs`) も guest/exports*.golden から作る (build/exports.rs)。x64 の版との
//! 違いの表 (`OUT_DIR/x64_exports_table.rs`) は guest/x64exports.golden・x64exportsrt.golden と合わせて作る。
//! 文字コード・文字の種類・並べ方・地域の表は sake-kernel32-core の build.rs が作る。

#[path = "build/exports.rs"]
mod exports;

use std::path::Path;

use sake_tablegen::{Done, emit, of, read, write};

/// export の名前の表 (guest/exports*.golden の全てから) と、x64 の版との違いの表、序数の表。
fn exports_table(guest: &Path, out: &Path) -> Done {
    let text = exports::goldens(guest)?.iter().map(|golden| read(golden)).collect::<Result<String, _>>()?;
    write(out, "exports_table.rs", &of("exports*.golden", exports::generate(&text))?)?;
    let wide = ["x64exports.golden", "x64exportsrt.golden"].iter().map(|golden| read(&guest.join(golden))).collect::<Result<String, _>>()?;
    write(out, "x64_exports_table.rs", &of("x64exports*.golden", exports::generate_wide(&text, &wide))?)?;
    emit(out, &guest.join("ordinals.golden"), "ordinals_table.rs", exports::generate_ordinals)
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    exports_table(guest, out)
}
