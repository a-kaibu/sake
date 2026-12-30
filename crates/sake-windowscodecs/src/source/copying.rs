//! 源の画素をゲストへ写す。

use super::*;
use sake::win::step::{Guest, concluded};
use sake_windowscodecs_core::source::pixels::pasted as written;
pub(crate) use sake_windowscodecs_core::source::Buffer;

/// 詰めた一行を置き場の `at` に書く ([`table::pixels::pasted`])。
///
/// # 契約
/// - 拒む: 読めないか書けなければ access violation の答え
/// - 後: 行を書いた @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8], (Format, u32), bool) -> Result<(), Halt>)]
pub(crate) fn pasted(ctx: &mut Ctx<'_, '_, Windowscodecs>, at: Va, line: &[u8], picture: (Format, u32), whole: bool) -> Result<(), Halt> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    let written = written(&mut Guest::new(env, process), at, line, picture, whole);
    written.map_err(|halt| match concluded(ctx, "IWICBitmapSource::CopyPixels", Err(halt)) {
        Ok(reply) => Halt::Answer(reply),
        Err(end) => Halt::End(end),
    })
}

/// 読んだ行を、行の幅 `stride` の置き場 `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 行ごとに置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
pub(crate) fn laid(ctx: &mut Ctx<'_, '_, Windowscodecs>, rows: &Rows, (format, width): (Format, u32), (out, stride): (Va, u32)) -> Result<(), Halt> {
    let row = row_len(format, width)?;
    let placed = Grid { at: out.get(), stride };
    for (y, line) in (0..).zip(rows.bytes.chunks(row.max(1))) {
        pasted(ctx, Va::new(placed.row(y)), line, (format, width), rows.whole)?;
    }
    Ok(())
}

/// 引数の WICRect の語。NULL なら絵の全体。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 矩形の四つの語 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, Size) -> Result<[i32; 4], Halt>)]
pub(crate) fn words_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, rect: Va, whole: Size) -> Result<Words, Halt> {
    let [x, y, width, height] = if rect.get() == 0 { [0, 0, whole.width, whole.height] } else { read::<[u32; 4]>(ctx, rect)? };
    Ok([x.cast_signed(), y.cast_signed(), width.cast_signed(), height.cast_signed()])
}

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: [`foreign::answered`] の答え。他の物なら `None` @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, foreign::Call) -> Result<Option<Reply>, End>)]
pub(super) fn guest(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: foreign::Call) -> Result<Option<Reply>, End> {
    match foreign::answered(ctx, this, call) {
        Ok(reply) => Ok(reply),
        Err(Halt::Answer(reply)) => Ok(Some(reply)),
        Err(Halt::End(end)) => Err(end),
    }
}
