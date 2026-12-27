//! D3DXCreateTextureFromFileInMemory・FromFileA・FromFileW と Ex の版。
//!
//! 画像の情報から大きさと形式を決めて [`super::texture`] の流れでテクスチャを作り、段ごとに面へ画素を書く。呼ぶ方法と順は
//! guest/d3dxtexfile.golden と guest/d3dxtexpath.golden の通り。画素の直し方は [`sake_d3dx9_core::load`] にある。一つ呼ぶごとに [`Job`] を続きに入れて待つ。
//! 画像はゲストのメモリから使うたびに読み直す。ファイルの版は、読み終えた中身をゲストのヒープに置いて同じ流れに入り、答えるときに解く。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Answered, Pending, Reply, Whole};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Hinstance, Color, ComObject, Extent as Side, Flags, D3dFormat, ValueType};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use kome::IoId;
use super::resource;
use super::needs;
use sake_kernel32::folders::Chars;
use sake::win::leaf::{self, Finished};
use sake::win::state;
use sake::win::error::WinError;
use sake_d3dx9_core::address::{Rows, Slices, Stride};
use sake_d3dx9_core::bitmap::{self, Bitmap, MipFilter, Place, Unread};
use sake_d3dx9_core::dxt::{self, Codec};
use sake_d3dx9_core::image::{self, FileFormat, Info, Resource};
use sake_d3dx9_core::load::{self as rules, Cells, Colors, Filter, Format, Image, Refused, Solid};
use sake_d3dx9_core::texture::Extent;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::image as reading;
use super::load::write_rows;
use super::{D3dx9, cases::D3dx9Case, profile::Asked, texture, texture::{DEVICE9EX, Shape}};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 30] = [
    api!(D3dx9, "D3DXCreateTextureFromFileA", from_file_a),
    api!(D3dx9, "D3DXCreateTextureFromFileExA", from_file_ex_a),
    api!(D3dx9, "D3DXCreateTextureFromFileExW", from_file_ex_w),
    api!(D3dx9, "D3DXCreateTextureFromFileW", from_file_w),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemory", from_memory),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemoryEx", from_memory_ex),
    api!(D3dx9, "D3DXCreateTextureFromResourceA", from_resource_a),
    api!(D3dx9, "D3DXCreateTextureFromResourceExA", from_resource_ex_a),
    api!(D3dx9, "D3DXCreateTextureFromResourceExW", from_resource_ex_w),
    api!(D3dx9, "D3DXCreateTextureFromResourceW", from_resource_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileA", cube_from_file_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExA", cube_from_file_ex_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceA", cube_from_resource_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExA", cube_from_resource_ex_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileW", cube_from_file_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExW", cube_from_file_ex_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceW", cube_from_resource_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExW", cube_from_resource_ex_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileA", volume_from_file_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExA", volume_from_file_ex_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceA", volume_from_resource_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExA", volume_from_resource_ex_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileW", volume_from_file_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExW", volume_from_file_ex_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceW", volume_from_resource_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExW", volume_from_resource_ex_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemory", cube_from_memory),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemoryEx", cube_from_memory_ex),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemory", volume_from_memory),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemoryEx", volume_from_memory_ex),
];

/// D3DERR_INVALIDCALL でない失敗。立方体でない画像の立方体テクスチャ (guest/d3dxtexcube.golden)。
const E_FAIL: u32 = 0x8000_4005;
/// キューブの面の数。
const FACES: u32 = 6;

const NAME: &str = "D3DXCreateTextureFromFileInMemory";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// D3DX_DEFAULT。
const DEFAULT: u32 = 0xFFFF_FFFF;
/// D3DX_DEFAULT_NONPOW2。
const NONPOW2: u32 = 0xFFFF_FFFE;
/// D3DX_FROM_FILE。
const FROM_FILE: u32 = 0xFFFF_FFFD;
/// D3DPOOL_DEFAULT。
const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
const POOL_SYSTEMMEM: u32 = 2;
/// D3DFMT_A8P8 と D3DFMT_P8。
const A8P8: u32 = 40;
const P8: u32 = 41;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_READONLY。
const READONLY: u32 = 0x10;
/// D3DX_FILTER_BOX。下の段の D3DX_DEFAULT のフィルタ。
const BOX: u32 = 5;

/// IUnknown の表の欄。
const QUERY_INTERFACE: u32 = 0;
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の CreateTexture と UpdateTexture の欄。
const CREATE_TEXTURE: u32 = 23;
const UPDATE_TEXTURE: u32 = 31;
/// IDirect3DVolume9 の表の GetDesc・LockBox・UnlockBox の欄。
const VOLUME_DESC: u32 = 8;
const LOCK_BOX: u32 = 9;
const UNLOCK_BOX: u32 = 10;
/// D3DVOLUME_DESC のバイト数。
const VOLUME_DESC_BYTES: usize = 28;
/// IDirect3DTexture9 の表の GetType・GetLevelCount・GetSurfaceLevel の欄。立方体の GetCubeMapSurface と立体の GetVolumeLevel も同じ欄。
const GET_TYPE: u32 = 10;
const GET_LEVEL_COUNT: u32 = 13;
const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の表の GetDesc・LockRect・UnlockRect の欄。
const GET_DESC: u32 = 12;
const LOCK_RECT: u32 = 13;
const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 32;

/// 画像の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// ゲストのメモリ。
    #[save(1)]
    Memory,
    /// ANSI の名前のファイル。
    #[save(2)]
    Ansi(#[save(1)] Va),
    /// UTF-16 の名前のファイル。
    #[save(3)]
    Wide(#[save(1)] Va),
    /// モジュールの資源 (ANSI の名前)。
    #[save(4)]
    ResourceAnsi(#[save(1)] ResourceName),
    /// モジュールの資源 (UTF-16 の名前)。
    #[save(5)]
    ResourceWide(#[save(1)] ResourceName),
}

/// モジュールと資源の名前の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ResourceName {
    /// モジュール (NULL は実行ファイル)。
    #[save(1)]
    pub module: u32,
    /// 名前の番地 (番号ならその番号)。
    #[save(2)]
    pub name: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    #[save(1)]
    ask: Ask,
    /// 読み終えた中身。
    #[save(2)]
    bytes: Vec<u8>,
}

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 装置。
    #[save(1)]
    device: u32,
    /// ファイルの中身の番地 (ファイルの版は読み終えるまで 0)。
    #[save(2)]
    data: Va,
    /// ファイルのバイト数。
    #[save(3)]
    size: u32,
    /// 幅。
    #[save(4)]
    width: u32,
    /// 高さ。
    #[save(5)]
    height: u32,
    /// 段。
    #[save(6)]
    mips: u32,
    /// 使い方。
    #[save(7)]
    usage: u32,
    /// 形式。
    #[save(8)]
    format: u32,
    /// 置き場。
    #[save(9)]
    pool: u32,
    /// フィルタ。
    #[save(10)]
    filter: u32,
    /// 下の段のフィルタ。
    #[save(11)]
    mip_filter: u32,
    /// 色抜きの色。
    #[save(12)]
    key: u32,
    /// D3DXIMAGE_INFO の出力先 (NULL なら書かない)。
    #[save(13)]
    info: Va,
    /// テクスチャのポインタの出力先。
    #[save(14)]
    out: Va,
    /// 画像の出所。
    #[save(15, absent = Source::Memory)]
    source: Source,
    /// パレットの出力先 (NULL なら書かない)。
    #[save(16, absent = Va::new(0))]
    palette: Va,
    /// 立体の奥行き。
    #[save(17, absent = 1)]
    depth: u32,
    /// 作るテクスチャの形。
    #[save(18, absent = Shape::Flat)]
    shape: Shape,
}

/// 作ったテクスチャ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 呼び出し元へ渡すテクスチャ。
    #[save(1)]
    pub target: u32,
    /// DEFAULT の置き場に書くための SYSTEMMEM の写し (0 は無い)。
    #[save(2)]
    pub staging: u32,
    /// 幅。
    #[save(3)]
    pub width: u32,
    /// 高さ。
    #[save(4)]
    pub height: u32,
    /// 頼んだ段の数。
    #[save(5)]
    pub mips: u32,
    /// 形式。
    #[save(6)]
    pub format: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    pub depth: u32,
}

impl Job {
    /// ファイルを読んで置いたブロック。
    pub(super) const fn held(&self) -> Option<Va> {
        self.ask.held()
    }
}

impl Made {
    /// 画素を書くテクスチャ。
    const fn written(self) -> u32 {
        if self.staging == 0 { self.target } else { self.staging }
    }
}

/// 面の一つと、GetDesc とロックで分かったこと。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Surface {
    /// 面。
    #[save(1)]
    object: u32,
    /// 形式。
    #[save(2)]
    format: u32,
    /// 幅。
    #[save(3)]
    width: u32,
    /// 高さ。
    #[save(4)]
    height: u32,
    /// ロックした行の間のバイト数。
    #[save(5)]
    pitch: u32,
    /// ロックした番地。
    #[save(6)]
    bits: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    depth: u32,
    /// ロックした面の間のバイト数。
    #[save(8, absent = 0)]
    slice: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// Ex の装置かを聞く QueryInterface。
    #[save(1)]
    Pool,
    /// 見つかった IDirect3DDevice9Ex の Release。
    #[save(2)]
    PoolReleased,
    /// 写しの CreateTexture。
    #[save(3)]
    Staged,
    /// 画像から書く段の GetSurfaceLevel。
    #[save(4)]
    Surface,
    /// その GetDesc。
    #[save(5)]
    Described,
    /// その LockRect。
    #[save(6)]
    Locked,
    /// その AddRef。
    #[save(7)]
    Held,
    /// その UnlockRect。
    #[save(8)]
    Unlocked,
    /// その AddRef を返す Release。
    #[save(9)]
    Released,
    /// GetSurfaceLevel を返す Release。
    #[save(10)]
    Dropped,
    /// GetType。
    #[save(11)]
    Kind,
    /// GetLevelCount。
    #[save(12)]
    Count,
    /// 上の段を作る元の GetSurfaceLevel(0)。
    #[save(13)]
    Base,
    /// 下の段の GetSurfaceLevel。
    #[save(14)]
    Lower,
    /// 下の段の GetDesc。
    #[save(15)]
    LowerDescribed,
    /// 上の段の一度目の GetDesc。
    #[save(16)]
    UpperDescribed,
    /// 上の段の二度目の GetDesc。
    #[save(17)]
    UpperAgain,
    /// 上の段の LockRect。
    #[save(18)]
    UpperLocked,
    /// 上の段の AddRef。
    #[save(19)]
    UpperHeld,
    /// 下の段の二度目の GetDesc。
    #[save(20)]
    LowerAgain,
    /// 下の段の LockRect。
    #[save(21)]
    LowerLocked,
    /// 下の段の AddRef。
    #[save(22)]
    LowerHeld,
    /// 下の段の UnlockRect。
    #[save(23)]
    LowerUnlocked,
    /// 下の段の AddRef を返す Release。
    #[save(24)]
    LowerReleased,
    /// 上の段の UnlockRect。
    #[save(25)]
    UpperUnlocked,
    /// 上の段の AddRef を返す Release。
    #[save(26)]
    UpperReleased,
    /// 上の段の GetSurfaceLevel を返す Release。
    #[save(27)]
    UpperDropped,
    /// 最後の段の Release。
    #[save(28)]
    LastDropped,
    /// UpdateTexture。
    #[save(29)]
    Updated,
    /// 写しの Release。
    #[save(30)]
    StagingReleased,
    /// 失敗したときの、テクスチャの Release。
    #[save(31)]
    Abandoned,
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    ask: Ask,
    /// 作ったテクスチャ。
    #[save(2)]
    made: Made,
    /// 書いている段の面。
    #[save(3)]
    surface: Surface,
    /// 一つ上の段の面。
    #[save(4)]
    upper: Surface,
    /// 書いている段。
    #[save(5)]
    level: u32,
    /// 段の数。
    #[save(6)]
    levels: u32,
    /// 頼みの答え。
    #[save(7)]
    answer: u32,
    /// 待っている方法。
    #[save(8)]
    step: Step,
    /// 書いている立方体の面。
    #[save(9, absent = 0)]
    face: u32,
    /// ファイルから書いた最後の段。
    #[save(10, absent = 0)]
    loaded: u32,
}

/// D3DXCreateTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: 装置が NULL なら D3DERR_INVALIDCALL。他は Ex の装置かを聞いてから読み込む @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
fn from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// D3DXCreateTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] と同じ @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va)) -> Result<Reply, End>)]
fn from_memory_ex(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    (device, data, size, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va),
) -> Result<Reply, End> {
    if device.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let ask = Ask {
        device: device.0,
        data,
        size: size.0.cast_unsigned(),
        width: width.0.cast_unsigned(),
        height: height.0.cast_unsigned(),
        mips: mips.0.cast_unsigned(),
        usage: usage.0,
        format: format.0,
        pool: pool.0,
        filter: filter.0,
        mip_filter: mip_filter.0,
        key: key.0,
        info,
        out,
        source: Source::Memory,
        palette,
        depth: 1,
        shape: Shape::Flat,
    };
    start(ctx, ask)
}

/// D3DXCreateCubeTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
fn cube_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), shape: Shape::Cube, ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// D3DXCreateVolumeTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
fn volume_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), shape: Shape::Volume, ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// メモリの画像の Ex の版: 装置が NULL なら D3DERR_INVALIDCALL。
fn memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size): (ComObject, Va, Side), ask: Ask) -> Result<Reply, End> {
    if device.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    start(ctx, Ask { data, size: size.0.cast_unsigned(), ..ask })
}

/// D3DXCreateCubeTextureFromFileInMemoryEx の引数。
type CubeExArgs = (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeExArgs) -> Result<Reply, End>)]
fn cube_from_memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeExArgs) -> Result<Reply, End> {
    memory_ex(ctx, (device, data, size), wished(Ask::plain(device.0, Source::Memory, out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// D3DXCreateVolumeTextureFromFileInMemoryEx の引数。
type VolumeExArgs = (ComObject, Va, Side, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeExArgs) -> Result<Reply, End>)]
fn volume_from_memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeExArgs) -> Result<Reply, End> {
    memory_ex(ctx, (device, data, size), wished(Ask::plain(device.0, Source::Memory, out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// Ex でない版。装置が NULL でなければ、Ex の装置かを聞いてから画像を読む。
fn asking(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    if ask.device == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let job = Job { ask, made: Made { target: 0, staging: 0, width: 0, height: 0, mips: 0, format: 0, depth: 1 }, surface: Surface::default(), upper: Surface::default(), level: 0, levels: 0, answer: 0, step: Step::Pool, face: 0, loaded: 0 };
    invoke(ctx, ask.device, QUERY_INTERFACE, vec![Arg::Block(DEVICE9EX.to_vec()), Arg::Block(vec![0; 4])], job)
}

/// D3DXCreateTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::Ansi(path), out))
}

/// D3DXCreateTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::Wide(path), out))
}

/// D3DXCreateTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out))
}

/// D3DXCreateTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out))
}

/// Ex の版の、大きさの後から出力先の前までの引数。
type Wishes = (Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va);

/// 頼まれた大きさと、作るテクスチャの形。
#[derive(Clone, Copy)]
enum Dims {
    /// 幅と高さ。
    Flat(Side, Side),
    /// 立方体の一辺。
    Cube(Side),
    /// 幅と高さと奥行き。
    Volume(Side, Side, Side),
}

/// `ask` に大きさ `dims` と Ex の版の引数 `wishes` を入れる。
const fn wished(ask: Ask, dims: Dims, (mips, usage, format, pool, filter, mip_filter, key, info, palette): Wishes) -> Ask {
    let ask = Ask { mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, filter: filter.0, mip_filter: mip_filter.0, key: key.0, info, palette, ..ask };
    match dims {
        Dims::Flat(width, height) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), ..ask },
        Dims::Cube(edge) => Ask { width: edge.0.cast_unsigned(), height: edge.0.cast_unsigned(), shape: Shape::Cube, ..ask },
        Dims::Volume(width, height, depth) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), depth: depth.0.cast_unsigned(), shape: Shape::Volume, ..ask },
    }
}

/// Ex の版: 装置が NULL なら D3DERR_INVALIDCALL。
fn extended(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    if ask.device == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    begin(ctx, ask)
}

/// 資源の名前の出所。
fn resource(source: fn(ResourceName) -> Source, module: Hinstance, name: Va) -> Source {
    source(ResourceName { module: module.0, name })
}

/// Ex のファイルの版の引数。
type ExArgs = (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateTextureFromFileExA と W の共通。
fn file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): ExArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// Ex の資源の版の引数。
type ResourceArgs = (ComObject, Hinstance, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateTextureFromResourceExA と W の共通。
fn resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): ResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立方体の Ex のファイルの版の引数。
type CubeFileArgs = (ComObject, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromFileExA と W の共通。
fn cube_file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeFileArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立方体の Ex の資源の版の引数。
type CubeResourceArgs = (ComObject, Hinstance, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromResourceExA と W の共通。
fn cube_resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立体の Ex のファイルの版の引数。
type VolumeFileArgs = (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromFileExA と W の共通。
fn volume_file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeFileArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立体の Ex の資源の版の引数。
type VolumeResourceArgs = (ComObject, Hinstance, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromResourceExA と W の共通。
fn volume_resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// D3DXCreateTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ResourceArgs) -> Result<Reply, End>)]
fn from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: ResourceArgs) -> Result<Reply, End> {
    resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ResourceArgs) -> Result<Reply, End>)]
fn from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: ResourceArgs) -> Result<Reply, End> {
    resource_ex(ctx, Source::ResourceWide, args)
}

/// D3DXCreateTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ExArgs) -> Result<Reply, End>)]
fn from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: ExArgs) -> Result<Reply, End> {
    file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ExArgs) -> Result<Reply, End>)]
fn from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: ExArgs) -> Result<Reply, End> {
    file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateCubeTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn cube_from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::Ansi(path), out) })
}

/// D3DXCreateCubeTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn cube_from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateCubeTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeFileArgs) -> Result<Reply, End>)]
fn cube_from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeFileArgs) -> Result<Reply, End> {
    cube_file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateCubeTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeResourceArgs) -> Result<Reply, End>)]
fn cube_from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeResourceArgs) -> Result<Reply, End> {
    cube_resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateCubeTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn cube_from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::Wide(path), out) })
}

/// D3DXCreateCubeTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn cube_from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateCubeTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeFileArgs) -> Result<Reply, End>)]
fn cube_from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeFileArgs) -> Result<Reply, End> {
    cube_file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateCubeTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeResourceArgs) -> Result<Reply, End>)]
fn cube_from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeResourceArgs) -> Result<Reply, End> {
    cube_resource_ex(ctx, Source::ResourceWide, args)
}

/// D3DXCreateVolumeTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn volume_from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::Ansi(path), out) })
}

/// D3DXCreateVolumeTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn volume_from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateVolumeTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeFileArgs) -> Result<Reply, End>)]
fn volume_from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeFileArgs) -> Result<Reply, End> {
    volume_file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateVolumeTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeResourceArgs) -> Result<Reply, End>)]
fn volume_from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeResourceArgs) -> Result<Reply, End> {
    volume_resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateVolumeTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn volume_from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::Wide(path), out) })
}

/// D3DXCreateVolumeTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
fn volume_from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateVolumeTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeFileArgs) -> Result<Reply, End>)]
fn volume_from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeFileArgs) -> Result<Reply, End> {
    volume_file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateVolumeTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeResourceArgs) -> Result<Reply, End>)]
fn volume_from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeResourceArgs) -> Result<Reply, End> {
    volume_resource_ex(ctx, Source::ResourceWide, args)
}

/// 画像がメモリならそのまま [`start`]。ファイルなら開いて読み込みを出し、読み終えてから [`resumed`] で続ける。
///
/// # 契約
/// - 拒む: 読めない名前は access violation、読み込みを出せなければ `End`
/// - 後: 名前が NULL なら D3DERR_INVALIDCALL、開けなければ [`reading::open`] の答え @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Ask) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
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
fn from_resource(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, (chars, named): (Chars, ResourceName)) -> Result<Reply, End> {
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
pub(super) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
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
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, D3dx9>, io: IoId) -> Result<Option<Reply>, End> {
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
pub(super) fn released(ctx: &mut Ctx<'_, '_, D3dx9>, held: Option<Va>, reply: Reply) -> Result<Reply, End> {
    if let Some(block) = held
        && !matches!(reply, Reply::Call(_))
        && !ctx.heap_free(block.get())
    {
        return Err(state("読んだファイルを置いたブロックが無い"));
    }
    Ok(reply)
}

/// ゲストの画像の面と段 `place` を読み、その段からの情報と画素を返す。読めないか扱わない形なら止める。
fn picture(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, Place { face, level }: Place) -> Result<Result<(Info, Bitmap), Reply>, End> {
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
fn side(asked: u32, picture: u32) -> Result<u32, End> {
    match asked {
        DEFAULT => bitmap::power_of_two(picture).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredImage)),
        NONPOW2 | FROM_FILE => Ok(picture),
        0 => Err(unsupported(NAME, D3dx9Case::UnmeasuredTextureValue)),
        given => Ok(given),
    }
}

/// 画像の形式 `found` のテクスチャに頼む形式。
const fn wanted(found: u32, key: u32) -> u32 {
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
fn start(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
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
    const fn plain(device: u32, source: Source, out: Va) -> Ask {
        Ask { device, data: Va::new(0), size: 0, width: DEFAULT, height: DEFAULT, mips: DEFAULT, usage: 0, format: 0, pool: POOL_MANAGED, filter: DEFAULT, mip_filter: DEFAULT, key: 0, info: Va::new(0), out, source, palette: Va::new(0), depth: DEFAULT, shape: Shape::Flat }
    }

    /// ファイルを読んで置いたブロック。
    pub(super) const fn held(self) -> Option<Va> {
        match self.source {
            Source::Ansi(_) | Source::Wide(_) if self.data.get() != 0 => Some(self.data),
            Source::Memory | Source::Ansi(_) | Source::Wide(_) | Source::ResourceAnsi(_) | Source::ResourceWide(_) => None,
        }
    }

    /// 装置。
    pub(super) const fn device(self) -> u32 {
        self.device
    }

    /// 使い方。
    pub(super) const fn usage(self) -> u32 {
        self.usage
    }

    /// 置き場。
    pub(super) const fn pool(self) -> u32 {
        self.pool
    }

    /// 作るテクスチャの形。
    pub(super) const fn shape(self) -> Shape {
        self.shape
    }
}

/// テクスチャができた続き。DEFAULT の置き場は写しを作り、他は一番上の段を書き始める。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 次の方法の呼び出し @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn created(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask, made: Made) -> Result<Reply, End> {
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

fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::File(job))
}

/// 引数の無い方法を呼び、`step` で待つ。
fn plain(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, step: Step, job: Job) -> Result<Reply, End> {
    invoke(ctx, object, slot, Vec::new(), Job { step, ..job })
}

/// テクスチャの `level` 段目 (立方体は書いている面の) の面か立体を取る。
fn surface_level(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, texture: u32, level: u32, step: Step) -> Result<Reply, End> {
    let face = (job.ask.shape == Shape::Cube).then_some(Arg::Value(job.face));
    let args = face.into_iter().chain([Arg::Value(level), Arg::Block(vec![0; 4])]).collect();
    invoke(ctx, texture, GET_SURFACE_LEVEL, args, Job { step, ..job })
}

fn describe(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, step: Step) -> Result<Reply, End> {
    let (slot, size) = if job.ask.shape == Shape::Volume { (VOLUME_DESC, VOLUME_DESC_BYTES) } else { (GET_DESC, DESC_BYTES) };
    invoke(ctx, surface, slot, vec![Arg::Block(vec![0; size])], Job { step, ..job })
}

fn lock(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, flags: u32, step: Step) -> Result<Reply, End> {
    let (slot, size) = if job.ask.shape == Shape::Volume { (LOCK_BOX, 12) } else { (LOCK_RECT, 8) };
    invoke(ctx, surface, slot, vec![Arg::Block(vec![0; size]), Arg::Value(0), Arg::Value(flags)], Job { step, ..job })
}

/// 面か立体のロックを解く。
fn unlock(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, step: Step) -> Result<Reply, End> {
    let slot = if job.ask.shape == Shape::Volume { UNLOCK_BOX } else { UNLOCK_RECT };
    plain(ctx, surface, slot, step, job)
}

fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, End> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("装置に渡した中身が戻っていない"))
}

/// GetDesc の中身を面に入れる。
fn described(shape: Shape, surface: Surface, contents: &[Vec<u8>]) -> Result<Surface, End> {
    let (width, height, depth) = if shape == Shape::Volume { (word(contents, 0, 4)?, word(contents, 0, 5)?, word(contents, 0, 6)?) } else { (word(contents, 0, 6)?, word(contents, 0, 7)?, 1) };
    Ok(Surface { format: word(contents, 0, 0)?, width, height, depth, ..surface })
}

/// LockRect か LockBox の中身を面に入れる。ロックできない面は止める。
fn locked(shape: Shape, surface: Surface, succeeded: bool, contents: &[Vec<u8>]) -> Result<Surface, End> {
    if !succeeded {
        return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
    }
    let (slice, bits) = if shape == Shape::Volume { (word(contents, 0, 1)?, word(contents, 0, 2)?) } else { (0, word(contents, 0, 1)?) };
    Ok(Surface { pitch: word(contents, 0, 0)?, slice, bits, ..surface })
}

fn format_of(code: u32) -> Result<Format, End> {
    Format::from_code(code).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))
}

/// フィルタの旗を読む。拒む値は `None`。
fn filter_of(flags: u32) -> Result<Option<Filter>, End> {
    match Filter::read(flags) {
        Ok(filter) => Ok(Some(filter)),
        Err(Refused::Invalid) => Ok(None),
        Err(Refused::Unmeasured) => Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter)),
    }
}

/// `image` を `surface` のロックした所に直して書く。
fn paint(ctx: &mut Ctx<'_, '_, D3dx9>, surface: Surface, image: Image<'_>, filter: Filter, key: u32) -> Result<Result<(), Reply>, End> {
    let format = format_of(surface.format)?;
    let size = Size { width: surface.width, height: surface.height };
    let made = rules::load(image, format, size, filter, key).ok_or(state("読む画素が足りない"))?;
    let line = host_len(format.row_bytes(surface.width));
    write_rows(ctx, &made, line, (surface.bits, surface.pitch))
}

/// 面の間を詰めた `made` を、ロックした立体に書く。
fn paint_solid(ctx: &mut Ctx<'_, '_, D3dx9>, surface: Surface, made: &[u8], line: u32) -> Result<Result<(), Reply>, End> {
    let length = Rows { pitch: line, line, height: surface.height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
    for (z, slice) in (0u32..).zip(made.chunks_exact(host_len(length))) {
        let at = Stride { base: surface.bits, step: surface.slice }.at(z);
        if let Err(raised) = write_rows(ctx, slice, host_len(line), (at, surface.pitch))? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}

/// 画像を `filter` で段に書く。
fn paint_picture(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Result<u32, Reply>, End> {
    let Some(asked) = filter_of(job.ask.filter)? else { return Ok(Ok(INVALIDCALL)) };
    let filter = if job.ask.shape == Shape::Cube { asked.on_cube_face() } else { asked };
    let Ok((found, picture)) = picture(ctx, job.ask, Place { face: job.face, level: job.level })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
    let solid = job.surface.depth > 1 || found.depth > 1 && job.ask.shape == Shape::Volume;
    if solid && (matches!(job.surface.format, P8 | A8P8) || Codec::from_code(job.surface.format).is_some() || picture.blocks.is_some()) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad));
    }
    if solid {
        let format = format_of(job.surface.format)?;
        let pitch = picture.format.row_bytes(found.width);
        let slice_pitch = Rows { pitch, line: pitch, height: found.height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
        let slice = Image { format: picture.format, width: found.width, height: found.height, pitch, bytes: &picture.bytes };
        let source = Solid { slice, depth: found.depth, slice_pitch };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: found.width, height: found.height }, depth: found.depth }, cells) {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, job.ask.key).ok_or(state("読む画素が足りない"))?;
        return Ok(paint_solid(ctx, job.surface, &made, format.row_bytes(job.surface.width))?.map(|()| 0));
    }
    if matches!(job.surface.format, P8 | A8P8) {
        return Ok(paint_indices(ctx, job, &found, &picture)?.map(|()| 0));
    }
    let size = Size { width: found.width, height: found.height };
    if job.ask.shape == Shape::Cube && filter.unpinned_on_face(size, Size { width: job.surface.width, height: job.surface.height }) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
    }
    if let Some(codec) = Codec::from_code(job.surface.format) {
        return Ok(paint_blocks(ctx, job, (codec, filter), (size, &picture))?.map(|()| 0));
    }
    if let Some(codec) = picture.blocks {
        let colors = dxt::decode(codec, &picture.bytes, size, needs::x87_control(ctx)?).ok_or(state("読む画素が足りない"))?;
        let format = format_of(job.surface.format)?;
        let surface = Size { width: job.surface.width, height: job.surface.height };
        let made = rules::load_colors(Colors { size, colors: &colors }, format, surface, filter, job.ask.key).ok_or(state("読む画素が足りない"))?;
        let line = host_len(format.row_bytes(job.surface.width));
        return Ok(write_rows(ctx, &made, line, (job.surface.bits, job.surface.pitch))?.map(|()| 0));
    }
    let image = Image { format: picture.format, width: found.width, height: found.height, pitch: picture.format.row_bytes(found.width), bytes: &picture.bytes };
    Ok(paint(ctx, job.surface, image, filter, job.ask.key)?.map(|()| 0))
}

/// `size` の画像 `picture` を、大きさを変えずに塊の形式 `codec` の面に書く。
///
/// 同じ形式で辺が 4 の倍数の段は塊をそのまま写し、そうでなければ色にしてから塊にする (guest/d3dxtexdxt.golden)。
fn paint_blocks(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, (codec, filter): (Codec, Filter), (size, picture): (Size<u32>, &Bitmap)) -> Result<Result<(), Reply>, End> {
    let surface = job.surface;
    if (surface.width, surface.height) != (size.width, size.height) || job.ask.key != 0 {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad));
    }
    let made = blocks_made(ctx, (codec, filter.dither), size, (picture.blocks, picture.format, &picture.bytes))?;
    write_rows(ctx, &made, host_len(codec.row_bytes(size.width)), (surface.bits, surface.pitch))
}

/// `size` の段の画素 (塊の形式 `source` の塊か、`format` の画素) を、塊の形式 `codec` の中身にする。
pub(super) fn blocks_made(ctx: &mut Ctx<'_, '_, D3dx9>, (codec, dither): (Codec, bool), size: Size<u32>, (source, format, bytes): (Option<Codec>, Format, &[u8])) -> Result<Vec<u8>, End> {
    if dxt::copied(source, codec, size) {
        return Ok(bytes.to_vec());
    }
    let control = needs::x87_control(ctx)?;
    let colors = match source {
        Some(source) => dxt::decode(source, bytes, size, control),
        None if format == Format::A8R8G8B8 => bytes.as_chunks::<4>().0.iter().map(|pixel| Some(format.decode(pixel))).collect(),
        None => return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad)),
    };
    let colors = colors.ok_or(state("読む画素が足りない"))?;
    dxt::encode(codec, &colors, size, dither, control).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad))
}

/// 索引を持つ面に、大きさを変えずにパレットの画像を書く。
fn paint_indices(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, found: &Info, picture: &Bitmap) -> Result<Result<(), Reply>, End> {
    let surface = job.surface;
    let Some(indexed) = picture.indexed.as_ref().filter(|_| (surface.width, surface.height) == (found.width, found.height)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredPaletteChoice));
    };
    let (made, texel) = if surface.format == P8 { (indexed.p8().to_vec(), 1) } else { (indexed.a8p8(job.ask.key), 2) };
    write_rows(ctx, &made, host_len(Stride { base: 0, step: texel }.at(surface.width)), (surface.bits, surface.pitch))
}

/// 上の段のロックした画素を `mip_filter` で下の段に書く。
fn paint_upper(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Result<u32, Reply>, End> {
    let Ok((found, _)) = picture(ctx, job.ask, Place { face: job.face, level: 0 })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
    let asked = MipFilter::read(found, job.ask.mip_filter).filter;
    let filter = if asked == DEFAULT { filter_of(BOX)? } else { filter_of(asked)? };
    let Some(filter) = filter else { return Ok(Ok(INVALIDCALL)) };
    let upper = job.upper;
    if matches!(upper.format, P8 | A8P8) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredPaletteChoice));
    }
    let format = format_of(upper.format)?;
    let line = format.row_bytes(upper.width);
    let rows = Rows { pitch: upper.pitch, line, height: upper.height };
    let length = Slices { rows, pitch: upper.slice, depth: upper.depth }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
    let bytes = match ctx.read_vec_or_raise(Va::new(upper.bits), host_len(length))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let image = Image { format, width: upper.width, height: upper.height, pitch: upper.pitch, bytes: &bytes };
    if job.ask.shape == Shape::Volume {
        let source = Solid { slice: image, depth: upper.depth, slice_pitch: upper.slice };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: upper.width, height: upper.height }, depth: upper.depth }, cells) {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, 0).ok_or(state("読む画素が足りない"))?;
        return Ok(paint_solid(ctx, job.surface, &made, format.row_bytes(job.surface.width))?.map(|()| 0));
    }
    Ok(paint(ctx, job.surface, image, filter, 0)?.map(|()| 0))
}

/// 画像から段を書いた後。次の段か次の面を画像から書くか、一つ上の段から作るか、仕上げる。
fn after_picture(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    // 段の数はテクスチャに聞かず、作ったときの大きさから数える。
    let count = rules::level_count(job.made.mips, Size { width: job.made.width, height: job.made.height });
    let level = job.level.saturating_add(1);
    if level < count {
        let Ok((found, _)) = picture(ctx, job.ask, Place { face: job.face, level: job.level })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
        let unfiltered = MipFilter::read(found, job.ask.mip_filter).filter == 0;
        if found.mips <= 1 && unfiltered && found.file == FileFormat::Dds {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        if found.mips > 1 || unfiltered {
            return surface_level(ctx, Job { level, ..job }, job.made.written(), level, Step::Surface);
        }
    }
    // 立方体は、六つの面を画像から書き終えてから下の段を作る。
    let face = job.face.saturating_add(1);
    if job.ask.shape == Shape::Cube && face < FACES {
        return surface_level(ctx, Job { face, level: 0, ..job }, job.made.written(), 0, Step::Surface);
    }
    if level >= count {
        return complete(ctx, job);
    }
    plain(ctx, job.made.written(), GET_TYPE, Step::Kind, Job { face: 0, loaded: job.level, ..job })
}

/// 画素を書き終えた後。写しがあれば送り、ポインタを書いて答える。
fn complete(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    if job.made.staging != 0 {
        let args = vec![Arg::Value(job.made.staging), Arg::Value(job.made.target)];
        return invoke(ctx, job.ask.device, UPDATE_TEXTURE, args, Job { step: Step::Updated, ..job });
    }
    deliver(ctx, job)
}

fn deliver(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(job.ask.out, &job.made.target.to_le_bytes())?, Reply::Return(0)))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    let surface = job.surface.object;
    let upper = job.upper.object;
    match job.step {
        Step::Pool if succeeded => {
            let found = word(contents, 1, 0)?;
            plain(ctx, found, RELEASE, Step::PoolReleased, job)
        }
        Step::Pool => begin(ctx, job.ask),
        Step::PoolReleased => begin(ctx, Ask { pool: POOL_DEFAULT, ..job.ask }),
        Step::Staged => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredStaging));
            }
            let made = Made { staging: word(contents, 0, 0)?, ..job.made };
            surface_level(ctx, Job { made, ..job }, made.written(), 0, Step::Surface)
        }
        Step::Surface => {
            let object = word(contents, 0, 0)?;
            describe(ctx, Job { surface: Surface { object, ..Surface::default() }, ..job }, object, Step::Described)
        }
        Step::Described => {
            let job = Job { surface: described(job.ask.shape, job.surface, contents)?, ..job };
            lock(ctx, job, surface, NOSYSLOCK, Step::Locked)
        }
        Step::Locked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(ctx, surface, ADD_REF, Step::Held, job)
        }
        Step::Held => {
            let answer = match paint_picture(ctx, job)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            unlock(ctx, Job { answer, ..job }, surface, Step::Unlocked)
        }
        Step::Unlocked => plain(ctx, surface, RELEASE, Step::Released, job),
        Step::Released => plain(ctx, surface, RELEASE, Step::Dropped, job),
        Step::Dropped if job.answer != 0 => plain(ctx, job.made.target, RELEASE, Step::Abandoned, job),
        Step::Dropped => after_picture(ctx, job),
        Step::Kind => plain(ctx, job.made.written(), GET_LEVEL_COUNT, Step::Count, job),
        Step::Count => surface_level(ctx, Job { levels: result, ..job }, job.made.written(), job.level, Step::Base),
        Step::Base => {
            let upper = Surface { object: word(contents, 0, 0)?, ..Surface::default() };
            let level = job.level.saturating_add(1);
            surface_level(ctx, Job { upper, level, ..job }, job.made.written(), level, Step::Lower)
        }
        Step::Lower => {
            let object = word(contents, 0, 0)?;
            let job = Job { surface: Surface { object, ..Surface::default() }, ..job };
            // 立体の段は GetDesc を、上の段、下の段の順に一度ずつ呼ぶ (guest/d3dxtexcube.golden)。
            if job.ask.shape == Shape::Volume {
                return describe(ctx, job, upper, Step::UpperAgain);
            }
            describe(ctx, job, object, Step::LowerDescribed)
        }
        Step::LowerDescribed => describe(ctx, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, upper, Step::UpperDescribed),
        Step::UpperDescribed => describe(ctx, job, upper, Step::UpperAgain),
        Step::UpperAgain => {
            let job = Job { upper: described(job.ask.shape, job.upper, contents)?, ..job };
            lock(ctx, job, upper, NOSYSLOCK | READONLY, Step::UpperLocked)
        }
        Step::UpperLocked => {
            let job = Job { upper: locked(job.ask.shape, job.upper, succeeded, contents)?, ..job };
            plain(ctx, upper, ADD_REF, Step::UpperHeld, job)
        }
        Step::UpperHeld => describe(ctx, job, surface, Step::LowerAgain),
        Step::LowerAgain => lock(ctx, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, surface, NOSYSLOCK, Step::LowerLocked),
        Step::LowerLocked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(ctx, surface, ADD_REF, Step::LowerHeld, job)
        }
        Step::LowerHeld => {
            let answer = match paint_upper(ctx, job)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            if answer != 0 {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
            }
            unlock(ctx, job, surface, Step::LowerUnlocked)
        }
        Step::LowerUnlocked => plain(ctx, surface, RELEASE, Step::LowerReleased, job),
        Step::LowerReleased => unlock(ctx, job, upper, Step::UpperUnlocked),
        Step::UpperUnlocked => plain(ctx, upper, RELEASE, Step::UpperReleased, job),
        Step::UpperReleased => plain(ctx, upper, RELEASE, Step::UpperDropped, job),
        Step::UpperDropped => {
            let level = job.level.saturating_add(1);
            let job = Job { upper: job.surface, level, ..job };
            if level >= job.levels {
                return plain(ctx, job.upper.object, RELEASE, Step::LastDropped, job);
            }
            surface_level(ctx, job, job.made.written(), level, Step::Lower)
        }
        Step::LastDropped => {
            let face = job.face.saturating_add(1);
            if job.ask.shape == Shape::Cube && face < FACES {
                return surface_level(ctx, Job { face, level: job.loaded, ..job }, job.made.written(), job.loaded, Step::Base);
            }
            complete(ctx, job)
        }
        Step::Updated => plain(ctx, job.made.staging, RELEASE, Step::StagingReleased, job),
        Step::StagingReleased => deliver(ctx, job),
        Step::Abandoned => Ok(Reply::Return(job.answer)),
    }
}
