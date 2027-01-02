//! Unicode のデータ (guest/ucd/) から行分割と合成と用字系の表を、測った出力 (guest/) から両端揃えの広がり方と分析の用字系の表を `OUT_DIR` に作る。

#[path = "build/compositions.rs"]
mod compositions;
#[path = "build/dwfall.rs"]
mod dwfall;
#[path = "build/dwfonts.rs"]
mod dwfonts;
#[path = "build/dwbidi.rs"]
mod dwbidi;
#[path = "build/dwnumbers.rs"]
mod dwnumbers;
#[path = "build/dwgdi.rs"]
mod dwgdi;
#[path = "build/dwglyphs.rs"]
mod dwglyphs;
#[path = "build/dwscripts.rs"]
mod dwscripts;
#[path = "build/linebreak.rs"]
mod linebreak;
#[path = "build/scripts.rs"]
mod scripts;
#[path = "build/stretch.rs"]
mod stretch;
#[path = "build/ucd.rs"]
mod ucd;

use std::path::Path;

use sake_tablegen::{Done, emit, of, places, read, write, write_bytes};

/// DirectWrite の書体の集まりの表 (機械ごとの、二つの方式の、更新を確かめる前と後の出力から)。
fn dwfonts_table(guest: &Path, out: &Path) -> Done {
    let mut texts = dwfonts::MACHINES.map(|_| [const { String::new() }; 4]);
    for (machine, texts) in dwfonts::MACHINES.iter().zip(&mut texts) {
        for (name, text) in ["dwfonts", "dwfresh", "dwtypo", "dwtypofresh"].iter().zip(texts) {
            *text = read(&guest.join(format!("{name}.{}", machine.extension)))?;
        }
    }
    write(out, "dwfonts_table.rs", &dwfonts::generate(&texts)?)
}

/// DirectWrite の代わりの書体の表 (機械ごと) を全ての文字の測った出力から作る。
fn dwfall_table(guest: &Path, out: &Path) -> Done {
    let mut source = String::new();
    for (machine, extension) in [("WESTERN", "golden"), ("JAPANESE", "ja-golden")] {
        let golden = format!("dwfallmap.{extension}");
        let (table, files) = of(&golden, dwfall::generate(machine, &read(&guest.join(&golden))?))?;
        source.push_str(&table);
        for (name, bytes) in files {
            write_bytes(out, &name, &bytes)?;
        }
    }
    write(out, "dwfall_table.rs", &source)
}

/// IDWriteGdiInterop の GDI の名前の表 (機械ごと)。
fn dwgdi_table(guest: &Path, out: &Path) -> Done {
    let mut source = String::new();
    for (machine, extension) in [("WESTERN", "golden"), ("JAPANESE", "ja-golden")] {
        let golden = format!("dwgdiname.{extension}");
        source.push_str(&of(&golden, dwgdi::generate(machine, &read(&guest.join(&golden))?))?);
    }
    write(out, "dwgdi_table.rs", &source)
}

/// AnalyzeScript の用字系の表 (面ごと・前の字ごとの測った出力から一つ)。
fn dwscript_table(guest: &Path, out: &Path) -> Done {
    let mut measured = String::new();
    for name in ["dwsct0", "dwsct1", "dwsct2", "dwsct3", "dwsct14"] {
        for context in ["", "a"] {
            measured.push_str(&read(&guest.join(format!("{name}{context}.golden")))?);
        }
    }
    write(out, "script_table.rs", &dwscripts::generate(&measured)?)
}

fn main() -> Done {
    let (guest, out) = places()?;
    dwfonts_table(&guest, &out)?;
    dwfall_table(&guest, &out)?;
    dwgdi_table(&guest, &out)?;
    dwscript_table(&guest, &out)?;
    emit(&out, &guest.join("ucd/BidiClass.txt"), "bidi_class_table.rs", dwbidi::classes)?;
    emit(&out, &guest.join("dwnuml.golden"), "number_locale_table.rs", dwnumbers::locales)?;
    write(&out, "number_strong_table.rs", &dwnumbers::strong(&read(&guest.join("ucd/GeneralCategory.txt"))?, &read(&guest.join("ucd/Scripts.txt"))?)?)?;
    emit(&out, &guest.join("ucd/BidiBrackets.txt"), "bidi_bracket_table.rs", dwbidi::brackets)?;
    emit(&out, &guest.join("ucd/GeneralCategory.txt"), "mark_table.rs", dwglyphs::marks)?;
    emit(&out, &guest.join("ucd/BidiMirroring.txt"), "mirror_table.rs", dwglyphs::mirrors)?;
    for (machine, extension) in [("WESTERN", "golden"), ("JAPANESE", "ja-golden")] {
        let golden = format!("dwjustset.{extension}");
        let stretches = of(&golden, stretch::generate(&read(&guest.join(&golden))?))?;
        write_bytes(&out, &format!("dwstretch_{machine}.bin"), &stretches)?;
    }
    emit(&out, &guest.join("ucd/LineBreak.txt"), "linebreak_table.rs", linebreak::generate)?;
    write_bytes(&out, "dwcompositions.bin", &compositions::generate(&read(&guest.join("ucd/Compositions.txt"))?)?)?;
    write_bytes(&out, "dwscripts.bin", &scripts::generate(&read(&guest.join("ucd/Scripts.txt"))?)?)
}
