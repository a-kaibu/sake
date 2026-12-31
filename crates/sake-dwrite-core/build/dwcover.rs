//! 機械に無い書体のファイルが持つ文字の表を、測った出力 (guest/dwcover.golden) から作る。

use crate::dwfall::edges;

/// ファイルの名前と、ファイルの中の実体の番号と、持つ文字の範囲。
struct Face<'a> {
    file: &'a str,
    index: u32,
    runs: Vec<(u32, u32)>,
}

/// 行 `line` の、`初め-終わり` の並び。
fn ranges(line: &str) -> Result<Vec<(u32, u32)>, String> {
    let broken = || format!("範囲の書き方: {line}");
    let mut found = Vec::new();
    for word in line.split_whitespace() {
        let (first, last) = word.split_once('-').ok_or_else(broken)?;
        found.push((u32::from_str_radix(first, 16).map_err(|_| broken())?, u32::from_str_radix(last, 16).map_err(|_| broken())?));
    }
    Ok(found)
}

/// 測った出力 `golden` の書体。
fn read(golden: &str) -> Result<Vec<Face<'_>>, String> {
    let mut faces: Vec<Face<'_>> = Vec::new();
    for line in golden.lines() {
        if let Some(rest) = line.strip_prefix("face \"") {
            let broken = || format!("書体の行の書き方: {line}");
            let (file, index) = rest.split_once("\" ").ok_or_else(broken)?;
            faces.push(Face { file, index: index.parse().map_err(|_| broken())?, runs: Vec::new() });
        } else if line.starts_with(' ') {
            faces.last_mut().ok_or("書体の前の範囲")?.runs.extend(ranges(line)?);
        }
    }
    Ok(faces)
}

/// 測った出力 `golden` の、表の Rust のソース。
pub(crate) fn generate(golden: &str) -> Result<String, String> {
    let mut source = String::from("/// ファイルの名前、実体の番号、持つ文字の範囲の入る所と出る所。\nconst FACES: &[(&str, u32, &[[u8; 4]])] = &[\n");
    for face in read(golden)? {
        let words = edges(&face.runs)?;
        let listed: Vec<String> = words.as_chunks::<4>().0.iter().map(|word| format!("{word:?}")).collect();
        source.push_str(&format!("    ({:?}, {}, &[{}]),\n", face.file, face.index, listed.join(", ")));
    }
    source.push_str("];\n");
    Ok(source)
}
