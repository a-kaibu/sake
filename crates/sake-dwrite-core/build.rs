//! Unicode のデータ (guest/ucd/) から、行分割と合成と用字系の表を `OUT_DIR` に作る。

#[path = "build/compositions.rs"]
mod compositions;
#[path = "build/linebreak.rs"]
mod linebreak;
#[path = "build/scripts.rs"]
mod scripts;
#[path = "build/ucd.rs"]
mod ucd;

use sake_tablegen::{Done, emit, places, read, write_bytes};

fn main() -> Done {
    let (guest, out) = places()?;
    emit(&out, &guest.join("ucd/LineBreak.txt"), "linebreak_table.rs", linebreak::generate)?;
    write_bytes(&out, "dwcompositions.bin", &compositions::generate(&read(&guest.join("ucd/Compositions.txt"))?)?)?;
    write_bytes(&out, "dwscripts.bin", &scripts::generate(&read(&guest.join("ucd/Scripts.txt"))?)?)
}
