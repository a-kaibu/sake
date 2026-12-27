//! DrawText の並べ方: 区切り、行の分割と揃え、Draw の引数。

pub mod layout;
pub mod quads;
pub mod runs;
#[cfg(test)]
mod tests;

use layout::{Letter, Shaped, Span};
use runs::{Kind, Run};

/// `'\r'` は字の番号を持たない。`'\n'` とタブは空白の字の番号 `space` で幅が無い。`letters` は文字ごとの字の番号と送り幅。
/// 面に無い字があれば `None`。
///
/// # 契約
/// - 後: 並びは復帰を除いた字を順に覆う @test(returns_take_no_glyph)
#[must_use]
pub fn shape(runs: &[Run], letters: &[Letter], space: u16) -> Option<Shaped> {
    let mut shaped = Shaped { letters: Vec::new(), spans: Vec::new(), space };
    for run in runs {
        let first = shaped.letters.len();
        for letter in letters.get(run.start..run.end)? {
            let letter = match run.kind {
                Kind::Return => continue,
                Kind::Feed | Kind::Tab => Letter { glyph: space, advance: 0 },
                Kind::Words if letter.glyph == 0 => return None,
                Kind::Words => *letter,
            };
            shaped.letters.push(letter);
        }
        shaped.spans.push(Span { kind: run.kind, first, end: shaped.letters.len() });
    }
    Some(shaped)
}
