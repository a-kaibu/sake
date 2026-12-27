//! Windows 実機の ScriptPlace の進み (guest/uspkern.golden) と、書体の表から求めた詰め幅を比べる。
//!
//! 実機の記録は、GetCharWidthI の送り幅と ScriptPlace の進みを同じグリフの並びで書く。その差が詰め幅で、[`kerned`] の答えと同じ。

use sake_font::sysface::{Face, FontFile};
use sake_shape::{Em, Positioning, kerned};

/// 記録の書体の名前と、ファイル。
const FILES: [(&str, &str); 3] = [("Verdana", "verdana.ttf"), ("Segoe UI", "segoeui.ttf"), ("Microsoft Sans Serif", "micross.ttf")];

/// 一つの並びの記録。
struct Record {
    face: String,
    pixels: u32,
    glyphs: Vec<u16>,
    widths: Vec<i32>,
    steps: Vec<i32>,
}

/// `line` の `label` の後の、コンマで区切った数の並び。
fn numbers<T: std::str::FromStr>(line: &str, label: &str) -> Option<Vec<T>> {
    let (_, rest) = line.split_once(label)?;
    rest.split_whitespace().next()?.split(',').map(|number| number.parse().ok()).collect()
}

/// golden の記録の並び。見出しの行「書体 -高さ items 数 …」の後に、グリフと幅の行が続く。読めない行があれば `None`。
fn records(golden: &str) -> Option<Vec<Record>> {
    let mut made = Vec::new();
    let mut heading = None;
    for line in golden.lines() {
        if let Some((name, _)) = line.split_once(" items ") {
            let (face, pixels) = name.rsplit_once(" -")?;
            heading = Some((face.to_owned(), pixels.parse::<u32>().ok()?));
        } else if line.trim_start().starts_with("glyphs ") {
            let (face, pixels) = heading.take()?;
            let glyphs = numbers(line, "glyphs ")?;
            let widths = numbers(line, "widths ")?;
            let steps = numbers(line, "steps ")?;
            made.push(Record { face, pixels, glyphs, widths, steps });
        }
    }
    Some(made)
}

/// 記録の書体のファイルと、面の番号。
fn loaded(name: &str) -> Option<(FontFile, usize)> {
    let (_, file) = FILES.iter().find(|(face, _)| *face == name)?;
    let file = FontFile::parse(&sake_testkit::machine_font(file).ok()?)?;
    let english: Vec<u16> = name.encode_utf16().collect();
    let at = file.faces.iter().position(|face: &Face| face.english == english)?;
    Some((file, at))
}

#[test]
fn script_place_adds_the_kern_feature() {
    let golden = include_str!("../../../guest/uspkern.golden");
    let records = records(golden).expect("記録の行");
    assert_eq!(records.len(), golden.lines().filter(|line| line.contains(" items ")).count());
    let mut moved = 0_usize;
    for record in &records {
        let (file, at) = loaded(&record.face).expect("`sake-ci fonts` の置く書体");
        let face = &file.faces[at];
        // em の単位の大きさの送り幅は hmtx そのもの。違えば、実機が名前の違う書体へ置き換えて測っている。
        if record.pixels == u32::from(face.upm) {
            let designed: Vec<i32> = record.glyphs.iter().map(|glyph| i32::from(face.advances[usize::from(*glyph)])).collect();
            assert_eq!(designed, record.widths, "{} は実機の測った書体でない", record.face);
        }
        let tables = file.kerning(face).expect("表の目録");
        let tables = Positioning { gpos: tables.gpos.expect("GPOS"), gdef: tables.gdef };
        let found = kerned(tables, Em { pixels: record.pixels, units: face.upm }, &record.glyphs).expect("組める");
        let measured: Vec<i32> = record.steps.iter().zip(&record.widths).map(|(step, width)| step.strict_sub(*width)).collect();
        assert_eq!(found, measured, "{} -{} {:?}", record.face, record.pixels, record.glyphs);
        moved = moved.strict_add(usize::from(measured.iter().any(|add| *add != 0)));
    }
    assert!(moved > 0, "詰める組のある記録が要る");
}
