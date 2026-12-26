//! Windows 実機で測った表 (guest/) から、この crate が `include!` する表を `OUT_DIR` に作る。1252 の似た文字の表
//! (`bestfit_table.rs`、build/bestfit.rs、guest/bestfit.golden) と、並べ方の重み ([`sortkey`](src/sortkey.rs)) である。
//!
//! ASCII の文字の重みの表 (`sortkey_table.rs`) は guest/sortkey.golden、日本語の 2 バイトの文字の表 (`sortkey_japanese_table.rs`)
//! は guest/sortkeyja.ja-golden、932 の一つだけのバイトのキーの表 (`sortkey_lone_table.rs`) は guest/lonebyte.ja-golden、
//! 932 の ASCII でない文字の主の重みの表 (`sortkey932_table.rs`) は guest/sortkey932.txt (808 の日本語の Windows) から作る。

#[path = "build/bestfit.rs"]
mod bestfit;
#[path = "build/sortkey.rs"]
mod sortkey;

use sake_tablegen::{Done, emit};

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    emit(out, &guest.join("sortkey.golden"), "sortkey_table.rs", sortkey::generate)?;
    emit(out, &guest.join("sortkeyja.ja-golden"), "sortkey_japanese_table.rs", sortkey::japanese)?;
    emit(out, &guest.join("lonebyte.ja-golden"), "sortkey_lone_table.rs", sortkey::lone)?;
    emit(out, &guest.join("sortkey932.txt"), "sortkey932_table.rs", sortkey::generate_932)
}
