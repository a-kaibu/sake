//! 確かめる関数と作る関数の入口。

use super::*;

/// D3DXCheckTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
pub(super) fn check_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, mips, usage, format, pool): (ComObject, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Flat), [width, height, Va::new(0), mips, format], (usage.0, pool.0))
}

/// D3DXCheckCubeTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
pub(super) fn check_cube_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, size, mips, usage, format, pool): (ComObject, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Cube), [size, Va::new(0), Va::new(0), mips, format], (usage.0, pool.0))
}

/// D3DXCheckVolumeTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
pub(super) fn check_volume_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, depth, mips, usage, format, pool): (ComObject, Va, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Volume), [width, height, depth, mips, format], (usage.0, pool.0))
}

/// 要件を調べる。`places` は幅・高さ・奥行き・段・形式の値の番地 (NULL は指定なし)。
///
/// # 契約
/// - 拒む: 読めない・書けない番地は access violation
/// - 後: 装置が NULL か、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は装置に聞いて直した値を書く @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Shape), [Va; 5], (u32, u32)) -> Result<Reply, End>)]
pub(super) fn check(ctx: &mut Ctx<'_, '_, D3dx9>, (device, shape): (ComObject, Shape), places: [Va; 5], (usage, pool): (u32, u32)) -> Result<Reply, End> {
    if device.0 == 0 || rules::refused(rules::Storage { usage, pool }) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let mut given = [rules::DEFAULT, rules::DEFAULT, rules::DEFAULT, 0, 0];
    for (value, from) in given.iter_mut().zip(places) {
        if from.get() != 0 {
            *value = match ctx.read_or_raise::<u32>(from)? {
                Ok(word) => word,
                Err(reply) => return Ok(reply),
            };
        }
    }
    let [asked_width, asked_height, asked_depth, asked_mips, asked_format] = given;
    let request = Request { width: asked_width, height: asked_height, mips: asked_mips, usage, format: asked_format, pool, depth: asked_depth };
    let [width, height, depth, mips, format] = places;
    begin(ctx, Job { goal: Goal::Check { width, height, mips, format, depth }, device: device.0, request, step: Step::Extended, shape })
}

/// D3DXCreateTexture。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: [`make`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, mips, usage, format, pool, texture): (ComObject, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
    make(ctx, (device, Shape::Flat), request, texture)
}

/// D3DXCreateCubeTexture。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: [`make`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_cube_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, size, mips, usage, format, pool, texture): (ComObject, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: size.0.cast_unsigned(), height: rules::DEFAULT, mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
    make(ctx, (device, Shape::Cube), request, texture)
}

/// D3DXCreateVolumeTexture。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: [`make`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_volume_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, depth, mips, usage, format, pool, texture): (ComObject, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: depth.0.cast_unsigned() };
    make(ctx, (device, Shape::Volume), request, texture)
}

impl Job {
    /// ファイルを読んで置いたブロック。
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        match self.goal {
            Goal::File { ask } => ask.held(),
            Goal::Check { .. } | Goal::Create { .. } => None,
        }
    }
}

/// ファイルからのテクスチャを作る。[`make`] と同じ流れで、できた後は [`file::created`] が画素を書く。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は直した値で CreateTexture を呼ぶ @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(in crate::d3dx9) fn make_for_file(ctx: &mut Ctx<'_, '_, D3dx9>, ask: file::Ask, asked: Extent, format: u32) -> Result<Reply, End> {
    let request = Request { width: asked.width, height: asked.height, mips: asked.mips, usage: ask.usage(), format, pool: ask.pool(), depth: asked.depth };
    if rules::refused(rules::Storage { usage: request.usage, pool: request.pool }) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    // ファイルからは、MANAGED の問い合わせを二度とも装置に聞き始める前にする (キューブと立体と同じ)。
    let job = Job { goal: Goal::File { ask }, device: ask.device(), request, step: Step::Extended, shape: ask.shape() };
    if request.pool == MANAGED {
        return query_extended(ctx, Job { step: Step::ExtendedFirst, ..job });
    }
    begin(ctx, job)
}

/// テクスチャを作る。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 装置か出力先が NULL、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は直した値で装置の作る方法を呼び、その答え @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Shape), Request, Va) -> Result<Reply, End>)]
pub(super) fn make(ctx: &mut Ctx<'_, '_, D3dx9>, (device, shape): (ComObject, Shape), request: Request, texture: Va) -> Result<Reply, End> {
    if device.0 == 0 || texture.get() == 0 || rules::refused(rules::Storage { usage: request.usage, pool: request.pool }) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let job = Job { goal: Goal::Create { texture }, device: device.0, request, step: Step::Extended, shape };
    if request.pool == MANAGED && shape != Shape::Flat {
        return query_extended(ctx, Job { step: Step::ExtendedFirst, ..job });
    }
    begin(ctx, job)
}

/// 装置に聞き始める。置き場が scratch なら何も聞かずに直す。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: MANAGED は Ex の装置かを聞き、SCRATCH は [`finish`]、他は GetDirect3D を呼ぶ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let request = job.request;
    match request.pool {
        rules::SCRATCH => {
            let format = rules::scratch_format(request.format);
            finish(ctx, job, rules::adjusted(job.shape.kind(), asked(request), rules::Traits { usage: request.usage, format }, Fit::Scratch), format)
        }
        MANAGED => query_extended(ctx, Job { step: Step::Extended, ..job }),
        _ => ask_direct3d(ctx, job),
    }
}
