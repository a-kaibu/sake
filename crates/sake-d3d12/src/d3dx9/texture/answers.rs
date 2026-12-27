//! 装置に尋ねて、戻りを受ける。

use super::*;

/// `object` の表の `slot` 番目の方法を呼び、戻ったら `job` を続ける。
///
/// # 契約
/// - 拒む: [`leaf::call_method`] と同じ
/// - 後: [`leaf::call_method`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32, u32, Vec<Arg>, Job) -> Result<Reply, End>)]
pub(super) fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Texture(job))
}

/// 装置の QueryInterface(IDirect3DDevice9Ex) を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
pub(super) fn query_extended(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, QUERY_INTERFACE, vec![Arg::Block(DEVICE9EX.to_vec()), Arg::Block(vec![0; 4])], job)
}

/// 装置の GetDirect3D を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
pub(super) fn ask_direct3d(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, GET_DIRECT3D, vec![Arg::Block(vec![0; 4])], Job { step: Step::Direct3d, ..job })
}

/// 装置の GetDeviceCaps を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
pub(super) fn ask_caps(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, GET_DEVICE_CAPS, vec![Arg::Block(vec![0; CAPS_BYTES])], job)
}

/// `unit` の IDirect3D9 の CheckDeviceFormat を `number` 番目の形式について呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ。番号が表の外なら `End`
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Unit, u32, u64) -> Result<Reply, End>)]
pub(super) fn ask_format(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, unit: Unit, number: u32, supported: u64) -> Result<Reply, End> {
    let format = usize::try_from(number).ok().and_then(|at| FORMATS.get(at)).copied().ok_or(state("聞く形式の番号"))?;
    let args = [unit.adapter, unit.kind, unit.display, job.request.usage, job.shape.kind().resource(), format].map(Arg::Value).to_vec();
    invoke(ctx, unit.direct3d, CHECK_DEVICE_FORMAT, args, Job { step: Step::Format { unit, number, supported }, ..job })
}

/// 規則に渡す、頼まれた大きさと段。
pub(super) const fn asked(request: Request) -> Extent {
    Extent { width: request.width, height: request.height, depth: request.depth, mips: request.mips }
}

/// 渡した中身の最後の `at` 語目。
pub(super) fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.last().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("装置に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::d3dx9) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    match job.step {
        Step::Extended | Step::ExtendedFirst | Step::ExtendedAgain { .. } if succeeded => {
            let found = word(contents, 0)?;
            invoke(ctx, found, RELEASE, Vec::new(), Job { step: Step::ReleaseExtended, ..job })
        }
        Step::Extended => ask_direct3d(ctx, job),
        Step::ExtendedFirst => begin(ctx, job),
        Step::ReleaseExtended => Ok(Reply::Return(INVALIDCALL)),
        Step::Direct3d => {
            let direct3d = if succeeded { word(contents, 0)? } else { 0 };
            ask_caps(ctx, Job { step: Step::Caps { direct3d }, ..job })
        }
        Step::Caps { direct3d } => {
            let unit = Unit { direct3d, adapter: word(contents, 1)?, kind: word(contents, 0)?, display: 0 };
            let args = vec![Arg::Value(0), Arg::Block(vec![0; MODE_BYTES])];
            invoke(ctx, job.device, GET_DISPLAY_MODE, args, Job { step: Step::Mode { unit }, ..job })
        }
        Step::Mode { unit } => {
            if unit.direct3d == 0 {
                return ask_caps(ctx, Job { step: Step::Limits { format: job.request.format }, ..job });
            }
            ask_format(ctx, job, Unit { display: word(contents, 3)?, ..unit }, 0, 0)
        }
        Step::Format { unit, number, supported } => {
            let supported = if succeeded { Supported(supported).with(number) } else { Supported(supported) };
            match rules::next_question(rules::Question { requested: job.request.format, number }, succeeded) {
                Some(next) => ask_format(ctx, job, unit, next, supported.0),
                None => invoke(ctx, unit.direct3d, RELEASE, Vec::new(), Job { step: Step::ReleaseDirect3d { supported: supported.0 }, ..job }),
            }
        }
        Step::ReleaseDirect3d { supported } => match rules::choose(job.request.format, Supported(supported)) {
            Some(format) => ask_caps(ctx, Job { step: Step::Limits { format }, ..job }),
            None => Ok(Reply::Return(NOTAVAILABLE)),
        },
        Step::Limits { format } => {
            let limits = Limits { texture: word(contents, 15)?, max_width: word(contents, 22)?, max_height: word(contents, 23)?, max_volume: word(contents, 24)?, max_aspect: word(contents, 26)? };
            finish(ctx, job, rules::adjusted(job.shape.kind(), asked(job.request), rules::Traits { usage: job.request.usage, format }, Fit::Device(limits)), format)
        }
        Step::ExtendedAgain { width, height, mips, format } => create(ctx, job, Extent { width, height, depth: 1, mips }, format),
        Step::Created => Ok(Reply::Return(result)),
        Step::CreatedForFile { width, height, mips, format, depth } => {
            let Goal::File { ask } = job.goal else {
                return Err(state("ファイルでない頼みの CreateTexture"));
            };
            if !succeeded {
                return Ok(Reply::Return(result));
            }
            file::created(ctx, ask, file::Made { target: word(contents, 0)?, staging: 0, width, height, mips, format, depth })
        }
    }
}

/// 直した大きさ `size` と形式 `format` で頼みに答える。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 調べる頼みは値を書いて S_OK。作る頼みは CreateTexture を呼ぶ (MANAGED は先に Ex の装置かをもう一度聞く) @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Extent, u32) -> Result<Reply, End>)]
pub(super) fn finish(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, size: Extent, format: u32) -> Result<Reply, End> {
    // d3dx は能力から値を直すと、ERROR_MOD_NOT_FOUND を最後のエラーに残す (guest/d3dxtexpath.golden)。
    ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    match job.goal {
        Goal::Check { width, height, mips, format: to, depth } => {
            for (at, value) in [(width, size.width), (height, size.height), (depth, size.depth), (mips, size.mips), (to, format)] {
                if at.get() != 0
                    && let Err(reply) = ctx.write_or_raise(at, &value.to_le_bytes())?
                {
                    return Ok(reply);
                }
            }
            Ok(Reply::Return(0))
        }
        Goal::Create { .. } if job.request.pool == MANAGED && job.shape == Shape::Flat => {
            query_extended(ctx, Job { step: Step::ExtendedAgain { width: size.width, height: size.height, mips: size.mips, format }, ..job })
        }
        Goal::Create { .. } | Goal::File { .. } => create(ctx, job, size, format),
    }
}

/// 装置の形ごとの作る方法を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ。調べる頼みなら `End`
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Extent, u32) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, size: Extent, format: u32) -> Result<Reply, End> {
    let (out, step) = match job.goal {
        Goal::Create { texture } => (Arg::Value(texture.get()), Step::Created),
        Goal::File { .. } => (Arg::Block(vec![0; 4]), Step::CreatedForFile { width: size.width, height: size.height, mips: size.mips, format, depth: size.depth }),
        Goal::Check { .. } => return Err(state("作らない頼みの CreateTexture")),
    };
    let request = job.request;
    let (slot, sizes) = match job.shape {
        Shape::Flat => (CREATE_TEXTURE, vec![size.width, size.height]),
        Shape::Cube => (CREATE_CUBE_TEXTURE, vec![size.width]),
        Shape::Volume => (CREATE_VOLUME_TEXTURE, vec![size.width, size.height, size.depth]),
    };
    let rest = [size.mips, request.usage, format, request.pool].map(Arg::Value);
    let args = sizes.into_iter().map(Arg::Value).chain(rest).chain([out, Arg::Value(0)]).collect();
    invoke(ctx, job.device, slot, args, Job { step, ..job })
}
