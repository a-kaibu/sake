//! 機械のアダプタと出力の表。
//!
//! 実機 (guest/dxgifirst.golden、CI の Windows): 0 番は画面の出力を持ち、1 番は出力の無い
//! ソフトウェアのアダプタ。名前は二つとも「Microsoft Basic Render Driver」。どちらも Direct3D 11 の装置はソフトウェアの描画器が受け持つ。

use sake::guest::Va;
use sake::win::args::{ComObject, Index};
use super::object::{Kind, make, put};
use sake_d3d11_core::lives::Id;
use super::cases::DxgiCase;
use super::{Dxgi, INVALID_CALL, NOT_FOUND, UNSUPPORTED};
use sake::win::abi::{self, Guest};
use sake::end::End;
use sake::win::Reply;
use sake::win::adapters::DisplayAdapter;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::memstatus::PHYSICAL_LIMIT;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_user32::monitors::PRIMARY;

/// 一つのアダプタ (DXGI_ADAPTER_DESC の欄のうち、アダプタで違うもの)。
#[derive(Debug)]
struct Adapter {
    /// 名前。
    description: &'static str,
    /// PCI の製造元の番号。
    vendor: u32,
    /// PCI の装置の番号。
    device: u32,
    /// DXGI_ADAPTER_DESC1 の旗 (DXGI_ADAPTER_FLAG_SOFTWARE は 2)。
    flags: u32,
    /// どのアダプタか (LUID を決める)。
    which: DisplayAdapter,
    /// 画面の出力があるか。
    output: bool,
    /// DXGI_ADAPTER_DESC2 の描画と計算の仕事を切り替える細かさ。
    preemption: u32,
}

/// 機械のアダプタ (列挙の順)。
static ADAPTERS: [Adapter; 2] = [
    Adapter { description: "Microsoft Basic Render Driver", vendor: 0x1414, device: 0x8C, flags: 0, which: DisplayAdapter::Screen, output: true, preemption: 0 },
    Adapter { description: "Microsoft Basic Render Driver", vendor: 0x1414, device: 0x8C, flags: 2, which: DisplayAdapter::Software, output: false, preemption: 4 },
];

/// ソフトウェアの描画器 (D3D_DRIVER_TYPE_WARP) のアダプタの番号。
pub(crate) const SOFTWARE: usize = 1;

/// 共有のメモリの量 (物理のメモリの半分は 32 ビットに収まらない)。
const SHARED: u32 = PHYSICAL_LIMIT;

/// DXGI_ADAPTER_DESC の Description の文字数。
const DESCRIPTION: usize = 128;

/// CheckInterfaceSupport が版を答える IID (ID3D10Device と ID3D10Device1)。
const VERSIONED: [[u8; 16]; 2] = [
    [0x0F, 0x4C, 0x7E, 0x9B, 0x2C, 0x34, 0x06, 0x41, 0xA1, 0x9F, 0x4F, 0x27, 0x04, 0xF6, 0x89, 0xF0],
    [0x8F, 0x4C, 0x7E, 0x9B, 0x2C, 0x34, 0x06, 0x41, 0xA1, 0x9F, 0x4F, 0x27, 0x04, 0xF6, 0x89, 0xF0],
];

/// ソフトウェアの描画器の版 (CI の Windows の d3d10warp.dll の版)。
const DRIVER_VERSION: u64 = 0x000A_0000_65F4_8370;

/// DXGI_OUTPUT_DESC の DeviceName の文字数。
const NAME: usize = 32;

/// ゲストの番号 `index` のアダプタの番号。
///
/// # 契約
/// - 拒む: 表の外なら `None`
/// - 後: 表の中ならその番号 @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表の長さと比べるだけ)
fn at(index: u32) -> Option<usize> {
    usize::try_from(index).ok().filter(|index| *index < ADAPTERS.len())
}

/// `text` を UTF-16 で書き、残りを 0 にした `units` 文字の並び。
///
/// # 契約
/// - 後: 先頭が `text` で後ろが 0 の、2 * `units` バイト @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (並べるだけ)
fn wide(text: &str, units: usize) -> Vec<u8> {
    text.encode_utf16().chain(core::iter::repeat(0)).take(units).flat_map(u16::to_le_bytes).collect()
}

/// 面 `this` のアダプタの、表の行。
///
/// # 契約
/// - 拒む: アダプタでないか、表に無い番号なら `End`
/// - 後: 列挙の番号の行 @test(sake::guests dxgifirst::the_default_host_matches_windows)
fn listed(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: ComObject) -> Result<&'static Adapter, End> {
    ADAPTERS.get(ctx.dll().adapter(api, this.0)?.1).ok_or(state("アダプタの番号"))
}

/// DXGI_ADAPTER_DESC の 0x124 バイト。
///
/// # 契約
/// - 後: 名前、番号の欄、専用のメモリ 0、共有のメモリは物理メモリの半分、LUID @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// 篩型で絞らない: アダプタはどれでも (並べるだけ)
fn description(adapter: &Adapter) -> Vec<u8> {
    let mut bytes = wide(adapter.description, DESCRIPTION);
    for word in [adapter.vendor, adapter.device, 0, 0, 0, 0, SHARED] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&adapter.which.luid().bytes());
    bytes
}

/// 番号 `id` のアダプタに画面の出力があるか。
///
/// # 契約
/// - 拒む: アダプタでなければ内部の不変条件の違反
/// - 後: 出力のあるアダプタなら真 @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn shows(dxgi: &Dxgi, id: Id) -> Result<bool, End> {
    let Kind::Adapter { index } = dxgi.object(id)?.kind else {
        return Err(state("装置の持ち主がアダプタでない"));
    };
    Ok(ADAPTERS.get(index).is_some_and(|adapter| adapter.output))
}

/// IDXGIFactory::EnumAdapters と IDXGIFactory1::EnumAdapters1 (仮想関数の表はどちらも同じ面を返す)。
///
/// # 契約
/// - 拒む: 工場でないか、書けない出力先なら `End`
/// - 後: 番号のアダプタがあれば、尋ねるごとに新しい、工場の参照を一つ持つオブジェクトで S_OK。終わりの番号は NULL を書いて DXGI_ERROR_NOT_FOUND。出力先が NULL なら DXGI_ERROR_INVALID_CALL @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn enum_adapters(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::EnumAdapters";
    let factory = ctx.dll().id(API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let Some(index) = at(index.0) else {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(NOT_FOUND));
    };
    let made = make(ctx, Kind::Adapter { index }, vec![factory], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIAdapter::GetDesc。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先なら `End`
/// - 後: DXGI_ADAPTER_DESC を書いて S_OK @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIAdapter::GetDesc";
    let bytes = description(listed(ctx, API, this)?);
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIAdapter1::GetDesc1。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先なら `End`
/// - 後: DXGI_ADAPTER_DESC の後に旗を書いて S_OK @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIAdapter1::GetDesc1";
    let adapter = listed(ctx, API, this)?;
    let mut bytes = description(adapter);
    bytes.extend(adapter.flags.to_le_bytes());
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIAdapter2::GetDesc2。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先なら `End`
/// - 後: DXGI_ADAPTER_DESC1 の後に描画と計算の切り替えの細かさを書いて S_OK @test(sake::guests dxgimore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc2(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIAdapter2::GetDesc2";
    let adapter = listed(ctx, API, this)?;
    let mut bytes = description(adapter);
    for word in [adapter.flags, adapter.preemption, adapter.preemption] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIAdapter::CheckInterfaceSupport。
///
/// Windows が版を答えるのは Direct3D 10 の装置だけ (Direct3D 11 の装置は D3D11CreateDevice で尋ねる)。
///
/// # 契約
/// - 拒む: アダプタでないか、読めない IID、書けない出力先なら `End`
/// - 後: ID3D10Device と ID3D10Device1 は、出力先があれば描画器の版を書いて最後のエラーを 0 にして S_OK。他の IID は出力先に触らず DXGI_ERROR_UNSUPPORTED @test(sake::guests dxgimore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn check_interface_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIAdapter::CheckInterfaceSupport";
    ctx.dll().adapter(API, this.0)?;
    let asked: [u8; 16] = abi::read_value(ctx.process(), ctx.env(), iid).or_unsupported(API, DxgiCase::BadPointer)?;
    if !VERSIONED.contains(&asked) {
        return Ok(Reply::Return(UNSUPPORTED));
    }
    if out.get() != 0 {
        put(ctx, API, out.get(), &DRIVER_VERSION.to_le_bytes())?;
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIAdapter::EnumOutputs。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先なら `End`
/// - 後: 画面の出力のあるアダプタの 0 番は、アダプタの参照を一つ持つ新しい出力で S_OK。他は NULL を書いて DXGI_ERROR_NOT_FOUND @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn enum_outputs(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIAdapter::EnumOutputs";
    let (id, adapter) = ctx.dll().adapter(API, this.0)?;
    if index.0 != 0 || !ADAPTERS.get(adapter).is_some_and(|adapter| adapter.output) {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(NOT_FOUND));
    }
    let made = make(ctx, Kind::Output, vec![id], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIOutput::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: 画面の装置の名前、画面の長方形、つながっていて回していないこと、主なモニタを書いて S_OK @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn output_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIOutput::GetDesc";
    ctx.dll().id(API, this.0)?;
    let mut bytes = wide(r"\\.\DISPLAY1", NAME);
    let screen = super::needs::screen(ctx);
    for edge in [screen.left, screen.top, screen.right, screen.bottom] {
        bytes.extend_from_slice(&edge.to_le_bytes());
    }
    for word in [1, 1, PRIMARY] {
        bytes.extend_from_slice(&u32::to_le_bytes(word));
    }
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::GetAdapter — 装置を作ったアダプタ。
///
/// # 契約
/// - 拒む: 装置の面でないか、書けない出力先なら `End`
/// - 後: アダプタの主な面を書き、参照を一つ増やして S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    use super::object::face;
    use sake_d3d11_core::faces::Face;
    const API: &str = "IDXGIDevice::GetAdapter";
    let (device, _) = ctx.dll().device(API, this.0)?;
    let adapter = ctx.dll().parent(device)?;
    ctx.dll_mut().retain(adapter)?;
    let addr = face(ctx, adapter, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}
