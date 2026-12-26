//! Unicode のデータ (guest/ucd/) から行分割と合成と用字系の表を、測った出力 (guest/) から両端揃えの広がり方の表を `OUT_DIR` に作る。

#[path = "build/compositions.rs"]
mod compositions;
#[path = "build/linebreak.rs"]
mod linebreak;
#[path = "build/scripts.rs"]
mod scripts;
#[path = "build/stretch.rs"]
mod stretch;
#[path = "build/ucd.rs"]
mod ucd;

use sake_tablegen::{Done, emit, of, places, read, write_bytes};

fn main() -> Done {
    let (guest, out) = places()?;
    for (machine, extension) in [("WESTERN", "golden"), ("JAPANESE", "ja-golden")] {
        let golden = format!("dwjustset.{extension}");
        let stretches = of(&golden, stretch::generate(&read(&guest.join(&golden))?))?;
        write_bytes(&out, &format!("dwstretch_{machine}.bin"), &stretches)?;
    }
    emit(&out, &guest.join("ucd/LineBreak.txt"), "linebreak_table.rs", linebreak::generate)?;
    write_bytes(&out, "dwcompositions.bin", &compositions::generate(&read(&guest.join("ucd/Compositions.txt"))?)?)?;
    write_bytes(&out, "dwscripts.bin", &scripts::generate(&read(&guest.join("ucd/Scripts.txt"))?)?)
}
