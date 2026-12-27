//! 画像の出所ごとの入口。

use super::*;

/// D3DXLoadSurfaceFromMemory。
///
/// # 契約
/// - 拒む: 読む矩形か面の方法の番地が読めなければ access violation
/// - 後: 面か画素か読む矩形が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は面を聞いて書く @test(sake::guests d3dxload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End>)]
pub(super) fn load_surface_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, memory, format, pitch, _source_palette, from, filter, key): (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End> {
    if surface.0 == 0 || memory.get() == 0 || from.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let from = match rect_at(ctx, from)? {
        Ok(rect) => rect,
        Err(raised) => return Ok(raised),
    };
    let request = Request { surface: surface.0, to, memory, format: format.0, pitch: pitch.0, from, filter: filter.0, key: key.0, pixels: Pixels::Memory };
    begin(ctx, request, After::Answer)
}

/// 面の形を聞くところから始める。
pub(in crate::d3dx9) fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, after: After) -> Result<Reply, End> {
    invoke(ctx, request.surface, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], Job { request, step: Step::Described, after })
}

/// 画像の中身を読んだもの。
pub(super) struct Loaded {
    pub(super) info: Info,
    pub(super) picture: Bitmap,
}

/// `size` バイトの画像を番地 `data` から読む。読めなければ呼び出しの答え。
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, D3dx9>, data: Va, size: u32) -> Result<Result<Loaded, Reply>, End> {
    let bytes = match ctx.read_vec_or_raise(data, host_len(size))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let Some(info) = image::info(&bytes) else { return Ok(Err(Reply::Return(INVALIDDATA))) };
    match bitmap::decode_level(&bytes, info, 0) {
        Ok(picture) => Ok(Ok(Loaded { info: bitmap::loaded_info(info, &picture), picture })),
        Err(Unread::Broken) => Ok(Err(Reply::Return(INVALIDDATA))),
        Err(Unread::Unmeasured) => Err(unsupported(PICTURE_NAME, D3dx9Case::UnmeasuredImage)),
    }
}

/// 画像から面に読み込む。
///
/// # 契約
/// - 拒む: 読めないデータと矩形、書けない情報の出力先は access violation、扱わない画像なら `End`
/// - 後: 面かデータが NULL か大きさ 0 は D3DERR_INVALIDCALL、読めない画像は D3DXERR_INVALIDDATA。他は情報を書き、矩形が画像の外なら D3DERR_INVALIDCALL、そうでなければ面を呼ぶ @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 情報を書いた後で止まる
pub(super) fn load_picture(ctx: &mut Ctx<'_, '_, D3dx9>, wish: Wish, data: Va, pixels: Pixels) -> Result<Reply, End> {
    let size = match pixels {
        Pixels::Picture { size } | Pixels::Read { size } => size,
        Pixels::Memory | Pixels::Surface => return Err(state("画素の読み込みに画像の版が来た")),
    };
    if wish.surface == 0 || data.get() == 0 || size == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let found = match loaded(ctx, data, size)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    if wish.info.get() != 0 {
        let words: Vec<u8> = found.info.words().iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(raised) = ctx.write_or_raise(wish.info, &words)? {
            return Ok(raised);
        }
    }
    let from = if wish.from.get() == 0 {
        [0, 0, found.info.width, found.info.height]
    } else {
        match rect_at(ctx, wish.from)? {
            Ok(rect) => rect,
            Err(raised) => return Ok(raised),
        }
    };
    let [left, top, right, bottom] = from;
    if left > right || top > bottom || right > found.info.width || bottom > found.info.height {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let request = Request { surface: wish.surface, to: wish.to, memory: data, format: 0, pitch: 0, from, filter: wish.filter, key: wish.key, pixels };
    begin(ctx, request, After::Answer)
}

/// D3DXLoadSurfaceFromFileInMemory。
///
/// # 契約
/// - 拒む: [`load_picture`] と同じ
/// - 後: [`load_picture`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Capacity, Va, Flags, Color, Va)) -> Result<Reply, End>)]
pub(super) fn from_file_in_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, data, size, from, filter, key, info): (ComObject, Va, Va, Va, Capacity, Va, Flags, Color, Va)) -> Result<Reply, End> {
    let wish = Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info };
    load_picture(ctx, wish, data, Pixels::Picture { size: size.get() })
}

/// D3DXLoadSurfaceFromFileA。
///
/// # 契約
/// - 拒む: [`from_path`] と同じ
/// - 後: [`from_path`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
pub(super) fn from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, path, from, filter, key, info): (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_path(ctx, (Chars::Ansi, path), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// D3DXLoadSurfaceFromFileW。
///
/// # 契約
/// - 拒む: [`from_path`] と同じ
/// - 後: [`from_path`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
pub(super) fn from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, path, from, filter, key, info): (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_path(ctx, (Chars::Wide, path), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// ファイルを開いて全部を読み、[`resumed`] で [`load_picture`] する。
pub(super) fn from_path(ctx: &mut Ctx<'_, '_, D3dx9>, (chars, path): (Chars, Va), wish: Wish) -> Result<Reply, End> {
    if path.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    match reading::open(ctx, PICTURE_NAME, chars, path)? {
        Ok((io, file)) => {
            ctx.dll_mut().surface_reads.insert(io, Reading { wish, bytes: Vec::new() });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::D3dx9), answer: None }))
        }
        Err(reply) => Ok(reply),
    }
}

/// D3DXLoadSurfaceFromResourceA。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いて止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
pub(super) fn from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, module, name, from, filter, key, info): (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_resource(ctx, (Chars::Ansi, ResourceName { module: module.0, name }), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// D3DXLoadSurfaceFromResourceW。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いて止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
pub(super) fn from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, module, name, from, filter, key, info): (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_resource(ctx, (Chars::Wide, ResourceName { module: module.0, name }), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// 資源を引いてから [`load_picture`]。面は引いた後で見る。
pub(super) fn from_resource(ctx: &mut Ctx<'_, '_, D3dx9>, source: (Chars, ResourceName), wish: Wish) -> Result<Reply, End> {
    match resource::picture(ctx, PICTURE_NAME, source)? {
        Ok((data, size)) => load_picture(ctx, wish, data, Pixels::Picture { size }),
        Err(reply) => Ok(reply),
    }
}

/// ファイルを読み終えた。中身を覚える。答えは [`resumed`] が決める。
///
/// # 契約
/// - 拒む: [`reading::contents`] の拒むもの
/// - 後: 中身を覚える @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを閉じる前で止まる
pub(in crate::d3dx9) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
    let io = read.io;
    let bytes = reading::contents(ctx, PICTURE_NAME, read)?.to_vec();
    ctx.dll_mut().surface_reads.get_mut(&io).ok_or(state("覚えていない画像のファイルの読み込み"))?.bytes = bytes;
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// 読み終えた後の続き。面の読み込みでなければ `None`。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `End`
/// - 後: 中身をゲストのヒープに置いて [`load_picture`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
pub(in crate::d3dx9) fn resumed(ctx: &mut Ctx<'_, '_, D3dx9>, io: IoId) -> Result<Option<Reply>, End> {
    let Some(Reading { wish, bytes }) = ctx.dll_mut().surface_reads.remove(&io) else { return Ok(None) };
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(PICTURE_NAME, D3dx9Case::UnreadableImage))?;
    let base = ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let data = Va::new(base);
    let reply = match ctx.write_or_raise(data, &bytes)? {
        Ok(()) => load_picture(ctx, wish, data, Pixels::Read { size })?,
        Err(raised) => raised,
    };
    file::released(ctx, Some(data), reply).map(Some)
}
