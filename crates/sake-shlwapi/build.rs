//! 測った出力 (guest/) から、部分文字列を探す関数の比べ方の表 (`OUT_DIR/fold_table.rs`) を作る (build/fold.rs)。
//!
//! 元は guest/strfold0.golden から strfold7.golden・strsame.golden・strkind.golden (英語版の Windows) と、guest/strfoldja.txt・strsameja.txt・strkindja.txt
//! (日本語版)。

#[path = "build/fold.rs"]
mod fold;

use sake_tablegen::{places, read, write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (guest, out) = places()?;
    let folded = (0..8).map(|part| read(&guest.join(format!("strfold{part}.golden")))).collect::<Result<String, _>>()?;
    let [same, kinds, folded_ja, same_ja, kinds_ja] = ["strsame.golden", "strkind.golden", "strfoldja.txt", "strsameja.txt", "strkindja.txt"].map(|name| read(&guest.join(name)));
    let western = fold::Measured { folded: &folded, same: &same?, kinds: &kinds? };
    let japanese = fold::Measured { folded: &folded_ja?, same: &same_ja?, kinds: &kinds_ja? };
    write(&out, "fold_table.rs", &fold::generate(western, japanese)?)
}
