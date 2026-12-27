//! 面の説明から矩形を決め、呼ぶ形を作る。

use super::*;

pub(super) fn desc(contents: &[Vec<u8>]) -> Result<Desc, End> {
    // GetDesc の失敗は見ない (渡した中身は 0 のまま)。
    Ok(Desc { format: word(contents, 0, 0)?, pool: word(contents, 0, 3)?, width: word(contents, 0, 6)?, height: word(contents, 0, 7)? })
}

/// 番地の矩形か面の全体。
pub(super) fn rect_or_whole(ctx: &mut Ctx<'_, '_, D3dx9>, at: Va, of: Desc) -> Result<Result<[u32; 4], Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok([0, 0, of.width, of.height]));
    }
    rect_at(ctx, at)
}

/// 書く矩形と読む矩形。
pub(super) struct Rects {
    pub(super) to: [u32; 4],
    pub(super) from: [u32; 4],
}

pub(super) fn rects(ctx: &mut Ctx<'_, '_, D3dx9>, call: Call, pair: Pair) -> Result<Result<Rects, Reply>, End> {
    let to = match rect_or_whole(ctx, call.to, pair.target)? {
        Ok(rect) => rect,
        Err(raised) => return Ok(Err(raised)),
    };
    Ok(rect_or_whole(ctx, call.from, pair.source)?.map(|from| Rects { to, from }))
}

/// 面の中の、裏返っていない矩形か。
pub(super) const fn inside([left, top, right, bottom]: [u32; 4], of: Desc) -> bool {
    left <= right && top <= bottom && right <= of.width && bottom <= of.height
}

/// 矩形を引数の中身にする。
pub(super) fn block(words: &[u32]) -> Arg {
    Arg::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// 装置か面を一つ受け取る呼び出しの出力先。
pub(super) fn found() -> Vec<Arg> {
    vec![Arg::Block(vec![0; 4])]
}
