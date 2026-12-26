//! D3DXCheckTextureRequirements と D3DXCreateTexture、そのキューブと立体の版。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数の表の方法を呼んで聞く (guest/d3dxtexture.golden)。
//! 一つ呼ぶごとに [`Job`] を続きに入れて待つ。形式と大きさを直す規則は [`sake_d3dx9_core::texture`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{ComObject, D3dFormat, Extent as Side, Flags, ValueType};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::texture::{self as rules, Extent, FORMATS, Fit, Kind, Limits, Supported};
use sake_save::Save;

use super::{D3dx9, file, profile::Asked};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXCheckCubeTextureRequirements", check_cube_requirements),
    api!(D3dx9, "D3DXCheckTextureRequirements", check_requirements),
    api!(D3dx9, "D3DXCheckVolumeTextureRequirements", check_volume_requirements),
    api!(D3dx9, "D3DXCreateCubeTexture", create_cube_texture),
    api!(D3dx9, "D3DXCreateTexture", create_texture),
    api!(D3dx9, "D3DXCreateVolumeTexture", create_volume_texture),
];

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DERR_NOTAVAILABLE。
const NOTAVAILABLE: u32 = 0x8876_086A;
/// D3DPOOL_MANAGED。Direct3D 9Ex の装置では使えない。
const MANAGED: u32 = 1;
/// IID_IDirect3DDevice9Ex。
pub(super) const DEVICE9EX: [u8; 16] = [0xCE, 0x10, 0x8B, 0xB1, 0x49, 0x26, 0x5A, 0x40, 0x87, 0x0F, 0x95, 0xF7, 0x77, 0xD4, 0x31, 0x3A];

/// IUnknown の表の QueryInterface の欄。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の GetDirect3D の欄。
const GET_DIRECT3D: u32 = 6;
/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// IDirect3DDevice9 の表の GetDisplayMode の欄。
const GET_DISPLAY_MODE: u32 = 8;
/// IDirect3DDevice9 の表の CreateTexture の欄。
const CREATE_TEXTURE: u32 = 23;
/// IDirect3DDevice9 の表の CreateVolumeTexture の欄。
const CREATE_VOLUME_TEXTURE: u32 = 24;
/// IDirect3DDevice9 の表の CreateCubeTexture の欄。
const CREATE_CUBE_TEXTURE: u32 = 25;
/// IDirect3D9 の表の CheckDeviceFormat の欄。
const CHECK_DEVICE_FORMAT: u32 = 10;

/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = 304;
/// D3DDISPLAYMODE のバイト数。
const MODE_BYTES: usize = 16;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Goal {
    /// D3DXCheckTextureRequirements: 直した値を書く先 (NULL なら書かない)。
    #[save(1)]
    Check {
        /// 幅。
        #[save(1)]
        width: Va,
        /// 高さ。
        #[save(2)]
        height: Va,
        /// 段。
        #[save(3)]
        mips: Va,
        /// 形式。
        #[save(4)]
        format: Va,
        /// 奥行き。
        #[save(5, absent = Va::new(0))]
        depth: Va,
    },
    /// D3DXCreateTexture。
    #[save(2)]
    Create {
        /// テクスチャのポインタの出力先。
        #[save(1)]
        texture: Va,
    },
    /// ファイルからのテクスチャ。できたら画素を書く。
    #[save(3)]
    File {
        /// 呼び出し元の頼み。
        #[save(1)]
        ask: file::Ask,
    },
}

/// 頼まれた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 幅。
    #[save(1)]
    width: u32,
    /// 高さ。
    #[save(2)]
    height: u32,
    /// 段。
    #[save(3)]
    mips: u32,
    /// 使い方。
    #[save(4)]
    usage: u32,
    /// 形式。
    #[save(5)]
    format: u32,
    /// 置き場。
    #[save(6)]
    pool: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    depth: u32,
}

/// CheckDeviceFormat に渡す装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Unit {
    /// IDirect3D9 (0 は GetDirect3D が失敗した)。
    #[save(1)]
    direct3d: u32,
    /// D3DCAPS9 の AdapterOrdinal。
    #[save(2)]
    adapter: u32,
    /// D3DCAPS9 の DeviceType。
    #[save(3)]
    kind: u32,
    /// 表示モードの形式。
    #[save(4)]
    display: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 装置の QueryInterface(IDirect3DDevice9Ex)。
    #[save(1)]
    Extended,
    /// 見つかった IDirect3DDevice9Ex の Release。
    #[save(2)]
    ReleaseExtended,
    /// GetDirect3D。
    #[save(3)]
    Direct3d,
    /// 一度目の GetDeviceCaps。
    #[save(4)]
    Caps {
        /// IDirect3D9。
        #[save(1)]
        direct3d: u32,
    },
    /// GetDisplayMode。
    #[save(5)]
    Mode {
        /// CheckDeviceFormat に渡す装置 (表示の形式はまだ 0)。
        #[save(1)]
        unit: Unit,
    },
    /// CheckDeviceFormat。
    #[save(6)]
    Format {
        /// 渡した装置。
        #[save(1)]
        unit: Unit,
        /// 聞いた形式の番号。
        #[save(2)]
        number: u32,
        /// ここまでに使えると答えられた形式。
        #[save(3)]
        supported: u64,
    },
    /// IDirect3D9 の Release。
    #[save(7)]
    ReleaseDirect3d {
        /// 使えると答えられた形式。
        #[save(1)]
        supported: u64,
    },
    /// 二度目の GetDeviceCaps。
    #[save(8)]
    Limits {
        /// 使う形式。
        #[save(1)]
        format: u32,
    },
    /// CreateTexture の前の QueryInterface(IDirect3DDevice9Ex)。
    #[save(9)]
    ExtendedAgain {
        /// 幅。
        #[save(1)]
        width: u32,
        /// 高さ。
        #[save(2)]
        height: u32,
        /// 段。
        #[save(3)]
        mips: u32,
        /// 形式。
        #[save(4)]
        format: u32,
    },
    /// CreateTexture。
    #[save(10)]
    Created,
    /// キューブと立体を MANAGED で作る前の QueryInterface(IDirect3DDevice9Ex)。
    #[save(11)]
    ExtendedFirst,
    /// ファイルからのテクスチャの CreateTexture。
    #[save(12)]
    CreatedForFile {
        /// 幅。
        #[save(1)]
        width: u32,
        /// 高さ。
        #[save(2)]
        height: u32,
        /// 段。
        #[save(3)]
        mips: u32,
        /// 形式。
        #[save(4)]
        format: u32,
        /// 奥行き。
        #[save(5, absent = 1)]
        depth: u32,
    },
}

/// 作るテクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 平面。
    #[save(1)]
    Flat,
    /// キューブ。
    #[save(2)]
    Cube,
    /// 立体。
    #[save(3)]
    Volume,
}

impl Shape {
    /// 規則の形。
    ///
    /// # 契約
    /// - 後: 同じ形 @test(sake::guests d3dxcube::the_default_host_matches_windows)
    const fn kind(self) -> Kind {
        match self {
            Shape::Flat => Kind::Flat,
            Shape::Cube => Kind::Cube,
            Shape::Volume => Kind::Volume,
        }
    }
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    goal: Goal,
    /// 装置。
    #[save(2)]
    device: u32,
    /// 頼まれた値。
    #[save(3)]
    request: Request,
    /// 待っている方法。
    #[save(4)]
    step: Step,
    /// テクスチャの形。
    #[save(5, absent = Shape::Flat)]
    shape: Shape,
}

/// D3DXCheckTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
fn check_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, mips, usage, format, pool): (ComObject, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Flat), [width, height, Va::new(0), mips, format], (usage.0, pool.0))
}

/// D3DXCheckCubeTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
fn check_cube_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, size, mips, usage, format, pool): (ComObject, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Cube), [size, Va::new(0), Va::new(0), mips, format], (usage.0, pool.0))
}

/// D3DXCheckVolumeTextureRequirements。
///
/// # 契約
/// - 拒む: [`check`] と同じ
/// - 後: [`check`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End>)]
fn check_volume_requirements(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, depth, mips, usage, format, pool): (ComObject, Va, Va, Va, Va, Flags, Va, ValueType)) -> Result<Reply, End> {
    check(ctx, (device, Shape::Volume), [width, height, depth, mips, format], (usage.0, pool.0))
}

/// 要件を調べる。`places` は幅・高さ・奥行き・段・形式の値の番地 (NULL は指定なし)。
///
/// # 契約
/// - 拒む: 読めない・書けない番地は access violation
/// - 後: 装置が NULL か、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は装置に聞いて直した値を書く @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Shape), [Va; 5], (u32, u32)) -> Result<Reply, End>)]
fn check(ctx: &mut Ctx<'_, '_, D3dx9>, (device, shape): (ComObject, Shape), places: [Va; 5], (usage, pool): (u32, u32)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
fn create_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, mips, usage, format, pool, texture): (ComObject, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
    make(ctx, (device, Shape::Flat), request, texture)
}

/// D3DXCreateCubeTexture。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: [`make`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
fn create_cube_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, size, mips, usage, format, pool, texture): (ComObject, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: size.0.cast_unsigned(), height: rules::DEFAULT, mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
    make(ctx, (device, Shape::Cube), request, texture)
}

/// D3DXCreateVolumeTexture。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: [`make`] と同じ @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
fn create_volume_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (device, width, height, depth, mips, usage, format, pool, texture): (ComObject, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: depth.0.cast_unsigned() };
    make(ctx, (device, Shape::Volume), request, texture)
}

impl Job {
    /// ファイルを読んで置いたブロック。
    pub(super) const fn held(&self) -> Option<Va> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
pub(super) fn make_for_file(ctx: &mut Ctx<'_, '_, D3dx9>, ask: file::Ask, asked: Extent, format: u32) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Shape), Request, Va) -> Result<Reply, End>)]
fn make(ctx: &mut Ctx<'_, '_, D3dx9>, (device, shape): (ComObject, Shape), request: Request, texture: Va) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (比べて呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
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

/// `object` の表の `slot` 番目の方法を呼び、戻ったら `job` を続ける。
///
/// # 契約
/// - 拒む: [`leaf::call_method`] と同じ
/// - 後: [`leaf::call_method`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読めるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32, u32, Vec<Arg>, Job) -> Result<Reply, End>)]
fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Texture(job))
}

/// 装置の QueryInterface(IDirect3DDevice9Ex) を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
fn query_extended(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, QUERY_INTERFACE, vec![Arg::Block(DEVICE9EX.to_vec()), Arg::Block(vec![0; 4])], job)
}

/// 装置の GetDirect3D を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
fn ask_direct3d(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, GET_DIRECT3D, vec![Arg::Block(vec![0; 4])], Job { step: Step::Direct3d, ..job })
}

/// 装置の GetDeviceCaps を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job) -> Result<Reply, End>)]
fn ask_caps(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.device, GET_DEVICE_CAPS, vec![Arg::Block(vec![0; CAPS_BYTES])], job)
}

/// `unit` の IDirect3D9 の CheckDeviceFormat を `number` 番目の形式について呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ。番号が表の外なら `End`
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Unit, u32, u64) -> Result<Reply, End>)]
fn ask_format(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, unit: Unit, number: u32, supported: u64) -> Result<Reply, End> {
    let format = usize::try_from(number).ok().and_then(|at| FORMATS.get(at)).copied().ok_or(state("聞く形式の番号"))?;
    let args = [unit.adapter, unit.kind, unit.display, job.request.usage, job.shape.kind().resource(), format].map(Arg::Value).to_vec();
    invoke(ctx, unit.direct3d, CHECK_DEVICE_FORMAT, args, Job { step: Step::Format { unit, number, supported }, ..job })
}

/// 規則に渡す、頼まれた大きさと段。
const fn asked(request: Request) -> Extent {
    Extent { width: request.width, height: request.height, depth: request.depth, mips: request.mips }
}

/// 渡した中身の最後の `at` 語目。
fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.last().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("装置に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (書くか呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Extent, u32) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, size: Extent, format: u32) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 値はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, Extent, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, size: Extent, format: u32) -> Result<Reply, End> {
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
