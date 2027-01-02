//! 大文字小文字の完全な畳み込み。表は Unicode 17.0.0 の CaseFolding.txt の C と F の行 (Unicode License v3)。

/// 表の一行: 畳む文字と、畳んだ三つまでの文字 (無い所は 0)。どれも 3 バイトの大きい桁から。畳む文字の順に並ぶ。
const ROWS: &[u8] = include_bytes!("fold.bin");
/// 一行のバイト数。
const ROW: usize = 12;

/// 3 バイトの番号。
const fn number(a: u8, b: u8, c: u8) -> u32 {
    u32::from_be_bytes([0, a, b, c])
}

/// `character` を畳んだ文字の並び。
pub fn fold(character: char) -> impl Iterator<Item = char> {
    let (rows, _) = ROWS.as_chunks::<ROW>();
    let code = u32::from(character);
    let at = rows.binary_search_by_key(&code, |&[a, b, c, ..]| number(a, b, c));
    let folded = match at.ok().and_then(|at| rows.get(at)) {
        Some(&[_, _, _, a, b, c, d, e, f, g, h, i]) => [char::from_u32(number(a, b, c)), char::from_u32(number(d, e, f)).filter(|one| *one != '\0'), char::from_u32(number(g, h, i)).filter(|one| *one != '\0')],
        None => [Some(character), None, None],
    };
    folded.into_iter().flatten()
}
