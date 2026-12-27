//! 画像の出所を読み、装置に尋ねて始める。

use super::*;

/// 画像がメモリならそのまま [`start`]。ファイルなら開いて読み込みを出し、読み終えてから [`resumed`] で続ける。
///
/// # 契約
/// - 拒む: 読めない名前は access violation、読み込みを出せなければ `End`
/// - 後: 名前が NULL なら D3DERR_INVALIDCALL、開けなければ [`reading::open`] の答え @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Ask) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    let (chars, path) = match ask.source {
        Source::Memory => return start(ctx, ask),
        Source::Ansi(path) => (Chars::Ansi, path),
        Source::Wide(path) => (Chars::Wide, path),
        Source::ResourceAnsi(named) => return from_resource(ctx, ask, (Chars::Ansi, named)),
        Source::ResourceWide(named) => return from_resource(ctx, ask, (Chars::Wide, named)),
    };
    if path.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    match reading::open(ctx, NAME, chars, path)? {
        Ok((io, file)) => {
            ctx.dll_mut().texture_reads.insert(io, Reading { ask, bytes: Vec::new() });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::D3dx9), answer: None }))
        }
        Err(reply) => Ok(reply),
    }
}

/// 資源の中身をメモリの画像として [`start`] する。
pub(super) fn from_resource(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, (chars, named): (Chars, ResourceName)) -> Result<Reply, End> {
    match resource::picture(ctx, NAME, (chars, named))? {
        Ok((data, size)) => start(ctx, Ask { data, size, source: Source::Memory, ..ask }),
        Err(reply) => Ok(reply),
    }
}

/// ファイルを読み終えた。中身を覚える。答えは [`resumed`] が決める。
///
/// # 契約
/// - 拒む: [`reading::contents`] の拒むもの
/// - 後: 中身を覚える @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを閉じる前で止まる
pub(in crate::d3dx9) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
    let io = read.io;
    let bytes = reading::contents(ctx, NAME, read)?.to_vec();
    ctx.dll_mut().texture_reads.get_mut(&io).ok_or(state("覚えていない画像のファイルの読み込み"))?.bytes = bytes;
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// 読み終えた後の続き。テクスチャの読み込みでなければ `None`。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `End`
/// - 後: 中身をゲストのヒープに置いて [`start`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
pub(in crate::d3dx9) fn resumed(ctx: &mut Ctx<'_, '_, D3dx9>, io: IoId) -> Result<Option<Reply>, End> {
    let Some(Reading { ask, bytes }) = ctx.dll_mut().texture_reads.remove(&io) else { return Ok(None) };
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(NAME, D3dx9Case::UnreadableImage))?;
    let base = ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let ask = Ask { data: Va::new(base), size, ..ask };
    let reply = match ctx.write_or_raise(ask.data, &bytes)? {
        Ok(()) => start(ctx, ask)?,
        Err(raised) => raised,
    };
    released(ctx, ask.held(), reply).map(Some)
}

/// `reply` が呼び出しの終わりなら、ファイルを読んで置いたブロックを解く。
///
/// # 契約
/// - 拒む: 解けないブロックは `End`
/// - 後: `reply` @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
pub(in crate::d3dx9) fn released(ctx: &mut Ctx<'_, '_, D3dx9>, held: Option<Va>, reply: Reply) -> Result<Reply, End> {
    if let Some(block) = held
        && !matches!(reply, Reply::Call(_))
        && !ctx.heap_free(block.get())
    {
        return Err(state("読んだファイルを置いたブロックが無い"));
    }
    Ok(reply)
}

/// ゲストの画像の面と段 `place` を読み、その段からの情報と画素を返す。読めないか扱わない形なら止める。
pub(super) fn picture(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, Place { face, level }: Place) -> Result<Result<(Info, Bitmap), Reply>, End> {
    let bytes = match ctx.read_vec_or_raise(ask.data, host_len(ask.size))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let Some(info) = image::info(&bytes) else { return Ok(Err(Reply::Return(INVALIDDATA))) };
    let at = MipFilter::read(info, ask.mip_filter).level(level);
    // DDS でない画像はどの段も同じ一枚なので、情報も変わらない。
    let shown = if info.file == FileFormat::Dds { bitmap::below(info, at).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredImage))? } else { info };
    let read = if ask.shape == Shape::Flat { bitmap::decode_level(&bytes, info, at) } else { bitmap::decode_place(&bytes, info, Place { face, level: at }) };
    match read {
        Ok(picture) => Ok(Ok((bitmap::loaded_info(shown, &picture), picture))),
        Err(Unread::Broken) => Ok(Err(Reply::Return(INVALIDDATA))),
        Err(Unread::Unmeasured) => Err(unsupported(NAME, D3dx9Case::UnmeasuredImage)),
    }
}

/// 頼まれた辺の長さ。D3DX_DEFAULT は画像の辺を 2 の冪に切り上げ、D3DX_DEFAULT_NONPOW2 と D3DX_FROM_FILE は画像の辺。
pub(super) fn side(asked: u32, picture: u32) -> Result<u32, End> {
    match asked {
        DEFAULT => bitmap::power_of_two(picture).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredImage)),
        NONPOW2 | FROM_FILE => Ok(picture),
        0 => Err(unsupported(NAME, D3dx9Case::UnmeasuredTextureValue)),
        given => Ok(given),
    }
}

/// 画像の形式 `found` のテクスチャに頼む形式。
pub(super) const fn wanted(found: u32, key: u32) -> u32 {
    let opaque = if found == Format::R8G8B8.code() { Format::X8R8G8B8.code() } else { found };
    if key == 0 {
        opaque
    } else if opaque == Format::X8R8G8B8.code() {
        Format::A8R8G8B8.code()
    } else if opaque == Format::L8.code() {
        Format::A8L8.code()
    } else if opaque == Format::L16.code() {
        Format::A16B16G16R16.code()
    } else {
        opaque
    }
}

/// 画像を読んで大きさを決め、テクスチャを作り始める。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: データか出力先が NULL か大きさ 0 は D3DERR_INVALIDCALL、読めない中身は D3DXERR_INVALIDDATA。他は情報を書いてテクスチャを作る @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Ask) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    if ask.data.get() == 0 || ask.size == 0 || ask.out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (found, decoded) = match picture(ctx, ask, Place { face: 0, level: 0 })? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let (width, height) = (side(ask.width, found.width)?, side(ask.height, found.height)?);
    let depth = if ask.shape == Shape::Volume { side(ask.depth, found.depth)? } else { 1 };
    let mips = match ask.mips {
        DEFAULT => 0,
        FROM_FILE => found.mips,
        given => given,
    };
    let format = match ask.format {
        // 24 ビットの画像は X8R8G8B8 を頼む。色抜きがあれば透明度のある形式を頼む。
        0 | FROM_FILE => wanted(found.loaded_format(mips != 1 && (width, height) != (1, 1)), ask.key),
        DEFAULT => return Err(unsupported(NAME, D3dx9Case::UnmeasuredTextureValue)),
        given => given,
    };
    if ask.info.get() != 0 {
        let words: Vec<u8> = found.words().iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(raised) = ctx.write_or_raise(ask.info, &words)? {
            return Ok(raised);
        }
    }
    // 立方体でない画像の立方体は、情報を書いてから失敗する (guest/d3dxtexcube.golden)。
    if ask.shape == Shape::Cube && found.resource != Resource::Cube {
        return Ok(Reply::Return(E_FAIL));
    }
    // パレットの無い画像は、パレットを白で埋める。
    if ask.palette.get() != 0 {
        let entries = decoded.indexed.map(|indexed| indexed.entries(ask.key)).absent(Absent::Windows("d3dxtexfile"), vec![0xFF; 1024]);
        if let Err(raised) = ctx.write_or_raise(ask.palette, &entries)? {
            return Ok(raised);
        }
    }
    texture::make_for_file(ctx, ask, Extent { width, height, depth, mips }, format)
}

impl Ask {
    /// Ex でない版の頼み。
    pub(super) const fn plain(device: u32, source: Source, out: Va) -> Ask {
        Ask { device, data: Va::new(0), size: 0, width: DEFAULT, height: DEFAULT, mips: DEFAULT, usage: 0, format: 0, pool: POOL_MANAGED, filter: DEFAULT, mip_filter: DEFAULT, key: 0, info: Va::new(0), out, source, palette: Va::new(0), depth: DEFAULT, shape: Shape::Flat }
    }

    /// ファイルを読んで置いたブロック。
    pub(in crate::d3dx9) const fn held(self) -> Option<Va> {
        match self.source {
            Source::Ansi(_) | Source::Wide(_) if self.data.get() != 0 => Some(self.data),
            Source::Memory | Source::Ansi(_) | Source::Wide(_) | Source::ResourceAnsi(_) | Source::ResourceWide(_) => None,
        }
    }

    /// 装置。
    pub(in crate::d3dx9) const fn device(self) -> u32 {
        self.device
    }

    /// 使い方。
    pub(in crate::d3dx9) const fn usage(self) -> u32 {
        self.usage
    }

    /// 置き場。
    pub(in crate::d3dx9) const fn pool(self) -> u32 {
        self.pool
    }

    /// 作るテクスチャの形。
    pub(in crate::d3dx9) const fn shape(self) -> Shape {
        self.shape
    }
}

/// テクスチャができた続き。DEFAULT の置き場は写しを作り、他は一番上の段を書き始める。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 次の方法の呼び出し @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(in crate::d3dx9) fn created(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, made: Made) -> Result<Reply, End> {
    let job = Job { ask, made, surface: Surface::default(), upper: Surface::default(), level: 0, levels: 1, answer: 0, step: Step::Surface, face: 0, loaded: 0 };
    if ask.pool == POOL_DEFAULT {
        if ask.shape != Shape::Flat {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredStaging));
        }
        let args = [made.width, made.height, made.mips, ask.usage, made.format, POOL_SYSTEMMEM].map(Arg::Value);
        let rest = args.into_iter().chain([Arg::Block(vec![0; 4]), Arg::Value(0)]).collect();
        return invoke(ctx, ask.device, CREATE_TEXTURE, rest, Job { step: Step::Staged, ..job });
    }
    surface_level(ctx, job, made.written(), 0, Step::Surface)
}
