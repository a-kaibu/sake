//! 源の画素を新しいビットマップへ写す。

use super::*;

/// GetResolution の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`
/// - 後: 横と縦の double の語 @test(sake::guests wicguestbmp::the_default_host_matches_windows)
pub(super) fn resolution_in(contents: &[Vec<u8>]) -> Result<[u32; 4], Halt> {
    let [across, down] = contents else { return Err(state("GetResolution に渡した場所").into()) };
    let words = |bytes: &[u8]| -> Result<[u32; 2], End> {
        let (words, _) = bytes.as_chunks::<4>();
        let [low, high] = words else { return Err(state("GetResolution に渡した場所")) };
        Ok([u32::from_le_bytes(*low), u32::from_le_bytes(*high)])
    };
    let [x0, x1] = words(across)?;
    let [y0, y1] = words(down)?;
    Ok([x0, x1, y0, y1])
}

/// 源に渡したパレットの物を離す。
///
/// # 契約
/// - 拒む: WIC の物でなければ `End`
/// - 後: 0 は何もしない @test(sake::guests wicguestbmp::the_default_host_matches_windows)
pub(crate) fn dropped(ctx: &mut Ctx<'_, '_, Windowscodecs>, palette: u32) -> Result<(), Halt> {
    if palette != 0 {
        drop_reference(ctx, API, palette)?;
    }
    Ok(())
}

/// ビットマップのブロックを取って、源の CopyPixels を呼ぶ。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`、源の表を読めなければ access violation
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, rect, format, .. } = copying;
    if copying.view {
        return viewed(ctx, copying);
    }
    let held = match bitmap::placed(ctx, format, rect.size) {
        Ok(held) => held,
        Err(halt) => {
            dropped(ctx, copying.palette)?;
            return Err(halt);
        }
    };
    let bytes = Grid { at: held.at, stride: held.stride }.wrapped_area(rect.size.height);
    let args = vec![Arg::Block(rect_bytes([rect.x, rect.y, rect.size.width, rect.size.height])), Arg::Value(held.stride), Arg::Value(bytes), Arg::Value(held.at)];
    asked(ctx, source, COPY_PIXELS, args, super::super::Step::Create(Step::Pixels(copying, held)))
}

/// 源を毎回読むビットマップを作り、源の参照を一つ持つ。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 出力先に新しいビットマップと S_OK @test(sake::guests wicview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn viewed(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, rect, format, resolution, palette, out, .. } = copying;
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    let bitmap = Bitmap { size: rect.size, format, resolution, palette: colors, locks: Locks::Free, pixels: Pixels::Guest(source) };
    hand_out(ctx, Object::Bitmap(bitmap), Va::new(out))?;
    Ok(series::methods(ctx, vec![Method::add_ref(source)], S_OK)?)
}

/// 画素を写した後でビットマップを作る。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返してブロックを返す。出力先に書けなければ access violation
/// - 後: 出力先に新しいビットマップと S_OK @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, held: Held, result: u32) -> Result<Reply, Halt> {
    let Copying { source, rect, format, resolution, palette, out, fill, view: _ } = copying;
    if failed(result) {
        dropped(ctx, palette)?;
        ctx.heap_return(held.at, "ビットマップの置き場")?;
        return Ok(Reply::Return(result));
    }
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    let bitmap = Bitmap { size: rect.size, format, resolution, palette: colors, locks: Locks::Free, pixels: Pixels::Held(held) };
    if let Some(fill) = fill {
        // 写しの間に源がこのビットマップを使って写し終えていれば、後の写しは捨てる。
        if lazy::source_of(ctx, fill.this).is_none() {
            bitmap::discard(ctx, &bitmap)?;
            return lazy::used(ctx, fill);
        }
        *object_mut(ctx, API, fill.this)? = Object::Bitmap(bitmap);
        return asked(ctx, source, RELEASE, Vec::new(), super::super::Step::Create(Step::Released(fill)));
    }
    hand_out(ctx, Object::Bitmap(bitmap), Va::new(out))?;
    Ok(Reply::Return(S_OK))
}
