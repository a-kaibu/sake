//! 測った出力 (guest/) から、本体が `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) は、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。1252 の似た文字の表は sake-kernel32-core が作る。
//! Windows の DLL の export の名前の表 (`OUT_DIR/exports_table.rs`) も guest/exports*.golden から作る (build/exports.rs)。x64 の版との
//! 違いの表 (`OUT_DIR/x64_exports_table.rs`) は guest/x64exports.golden と合わせて作る。
//! 文字の種類・並べ方・地域の表は sake-kernel32-core の build.rs が作る。

#[path = "build/exports.rs"]
mod exports;
#[path = "build/cp932.rs"]
mod cp932;

use std::path::Path;

use sake_tablegen::{Done, emit, of, read, write};

/// export の名前の表 (guest/exports*.golden の全てから) と、x64 の版との違いの表、序数の表。
fn exports_table(guest: &Path, out: &Path) -> Done {
    let text = exports::goldens(guest)?.iter().map(|golden| read(golden)).collect::<Result<String, _>>()?;
    write(out, "exports_table.rs", &of("exports*.golden", exports::generate(&text))?)?;
    emit(out, &guest.join("x64exports.golden"), "x64_exports_table.rs", |wide| exports::generate_wide(&text, wide))?;
    emit(out, &guest.join("ordinals.golden"), "ordinals_table.rs", exports::generate_ordinals)
}

/// 文字の表: 932 とコードページ。
fn letter_tables(out: &Path, cp932: &str) -> Done {
    write(out, "cp932_table.rs", &of("cp932.golden", cp932::generate(cp932))?)?;
    write(out, "pages_table.rs", &of("cp932.golden", cp932::pages(cp932))?)
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    let cp932 = read(&guest.join("cp932.golden"))?;
    letter_tables(out, &cp932)?;
    exports_table(guest, out)
}
