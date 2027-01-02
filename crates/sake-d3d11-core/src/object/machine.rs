//! 機械のアダプタと出力: 列挙・説明・画面の設定の一覧と、装置を作ったアダプタ。
//!
//! 実機 (guest/dxgifirst.golden・dxgimodes.golden、CI の Windows): 0 番は画面の出力を持ち、1 番は出力の無いソフトウェアのアダプタ。
//! 名前は二つとも「Microsoft Basic Render Driver」。どちらも Direct3D 11 の装置はソフトウェアの描画器が受け持つ。
//! 画面へ出せる形なら、一覧は EnumDisplaySettingsA の 32 ビットの設定と同じ大きさが同じ順に並び、走査は順次、拡大の仕方は決めない。

use sake_winapi::adapters::DisplayAdapter;
use sake_winapi::args::{ComObject, DxgiFormat, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::lookup::{self, missing};
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::modes::{Listed, Listing, Rate, Unmeasured, descriptions, listing, written};

mod handing;
pub use handing::{EnumAdapterByGpuPreference, EnumAdapterByLuid, EnumAdapters, EnumOutputs, EnumWarpAdapter, GetAdapter, Handing};
mod memory;
pub use memory::{get_desc3, query_video_memory, set_video_memory_reservation};
#[cfg(test)]
mod tests;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;
/// DXGI_ERROR_UNSUPPORTED。
const UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_MORE_DATA。
const MORE_DATA: u32 = 0x887A_0003;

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
pub const SOFTWARE: usize = 1;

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

/// アダプタと出力の方法が見る、オブジェクトの表と機械の画面と物理のメモリ。
pub struct Machine<'a> {
    /// オブジェクトの表。
    pub objects: &'a Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 画面の長方形 (左・上・右・下)。
    pub screen: [i32; 4],
    /// EnumDisplaySettingsA の並べる大きさ。
    pub sizes: &'a [(u32, u32)],
    /// 画面の刷新の速さ。
    pub refresh: u32,
    /// 主なモニタのハンドル。
    pub primary: u32,
    /// アダプタの共有のメモリの量。
    pub shared: u32,
}

/// `text` を UTF-16 で書き、残りを 0 にした `units` 文字の並び。
fn wide(text: &str, units: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for unit in text.encode_utf16().chain(core::iter::repeat(0)).take(units) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// 番号 `id` がアダプタなら、その列挙の番号。
fn index_of(objects: &Objects<Kind>, id: Id) -> Result<Option<usize>, Halt> {
    Ok(match lookup::object_of(objects, id)?.kind {
        Kind::Adapter { index, .. } => Some(index),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Output | Kind::Device(_) | Kind::SwapChain(_) => None,
    })
}

/// 番号 `id` のアダプタに画面の出力があるか。
///
/// # 契約
/// - 拒む: アダプタでなければ内部の不変条件の違反
/// - 後: 出力のあるアダプタなら真 @test(sake_d3d11_core::object::machine::tests::only_the_first_adapter_has_an_output) @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでなければ `Halt`。
pub fn shows(objects: &Objects<Kind>, id: Id) -> Result<bool, Halt> {
    let index = index_of(objects, id)?.ok_or_else(|| missing("装置の持ち主がアダプタでない"))?;
    Ok(ADAPTERS.get(index).is_some_and(|adapter| adapter.output))
}

/// 面 `this` のアダプタの番号と、列挙の番号。
fn adapter(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, usize), Halt> {
    let id = face_of(objects, this)?;
    let index = index_of(objects, id)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::NotAdapter.into()))?;
    Ok((id, index))
}

/// 面 `this` のオブジェクトの番号。
fn face_of(objects: &Objects<Kind>, this: ComObject) -> Result<Id, Halt> {
    objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))
}

/// 面 `this` のアダプタの、表の行。
fn listed(objects: &Objects<Kind>, this: ComObject) -> Result<&'static Adapter, Halt> {
    ADAPTERS.get(adapter(objects, this)?.1).ok_or_else(|| missing("アダプタの番号"))
}

/// DXGI_ADAPTER_DESC の後に語 `more` を並べて `out` へ書く。
fn describe(mut machine: Machine<'_>, (this, out): (ComObject, Va), more: fn(&Adapter) -> Vec<u32>) -> Result<Answer, Halt> {
    let adapter = listed(machine.objects, this)?;
    let mut bytes = wide(adapter.description, DESCRIPTION);
    for word in [adapter.vendor, adapter.device, 0, 0, 0, 0, machine.shared] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&adapter.which.luid().bytes());
    for word in more(adapter) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    machine.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDXGIAdapter::GetDesc。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先
/// - 後: DXGI_ADAPTER_DESC (名前、番号の欄、専用のメモリ 0、共有のメモリ、LUID) を書いて S_OK @test(sake_d3d11_core::object::machine::tests::descriptions_grow_by_the_version) @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか書けなければ `Halt`。
pub fn get_desc(machine: Machine<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    describe(machine, args, |_| Vec::new())
}

/// IDXGIAdapter1::GetDesc1。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先
/// - 後: DXGI_ADAPTER_DESC の後に旗を書いて S_OK @test(sake_d3d11_core::object::machine::tests::descriptions_grow_by_the_version) @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか書けなければ `Halt`。
pub fn get_desc1(machine: Machine<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    describe(machine, args, |adapter| vec![adapter.flags])
}

/// IDXGIAdapter2::GetDesc2。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先
/// - 後: DXGI_ADAPTER_DESC1 の後に描画と計算の切り替えの細かさを書いて S_OK @test(sake_d3d11_core::object::machine::tests::descriptions_grow_by_the_version) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか書けなければ `Halt`。
pub fn get_desc2(machine: Machine<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    describe(machine, args, |adapter| vec![adapter.flags, adapter.preemption, adapter.preemption])
}

/// IDXGIAdapter::CheckInterfaceSupport。
///
/// Windows が版を答えるのは Direct3D 10 の装置だけ (Direct3D 11 の装置は D3D11CreateDevice で尋ねる)。
///
/// # 契約
/// - 拒む: アダプタでないか、読めない IID、書けない出力先
/// - 後: ID3D10Device と ID3D10Device1 は、出力先があれば描画器の版を書いて最後のエラーを 0 にして S_OK。他の IID は出力先に触らず DXGI_ERROR_UNSUPPORTED @test(sake_d3d11_core::object::machine::tests::only_direct3d10_has_a_driver_version) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか読み書きできなければ `Halt`。
pub fn check_interface_support(mut machine: Machine<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    adapter(machine.objects, this)?;
    let asked = machine.guest.read::<16>(iid)?;
    if !VERSIONED.contains(&asked) {
        return Ok(Answer::new(UNSUPPORTED));
    }
    if out.get() != 0 {
        machine.guest.write(out, &DRIVER_VERSION.to_le_bytes())?;
    }
    Ok(Answer::fail(WinError::SUCCESS, 0))
}

/// IDXGIOutput::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先
/// - 後: 画面の装置の名前、画面の長方形、つながっていて回していないこと、主なモニタを書いて S_OK @test(sake_d3d11_core::object::machine::tests::an_output_shows_the_screen) @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// # Errors
///
/// 面でないか書けなければ `Halt`。
pub fn output_desc(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    face_of(machine.objects, this)?;
    let mut bytes = wide(r"\\.\DISPLAY1", NAME);
    for edge in machine.screen {
        bytes.extend_from_slice(&edge.to_le_bytes());
    }
    for word in [1, 1, machine.primary] {
        bytes.extend_from_slice(&u32::to_le_bytes(word));
    }
    machine.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDXGIOutput::GetDisplayModeList。
///
/// # 契約
/// - 拒む: 面でない、[`listing`] の拒む形、読み書きできない番地
/// - 後: STEREO か、数の置き場が NULL なら DXGI_ERROR_INVALID_CALL で何も書かない。設定の置き場が NULL なら数だけを書いて S_OK。他は数の入るだけ書き、足りなければ DXGI_ERROR_MORE_DATA、足りれば書いた数にして S_OK @test(sake_d3d11_core::object::machine::tests::a_short_mode_list_says_more_data) @test(sake::guests dxgimodes::the_default_host_matches_windows)
///
/// # Errors
///
/// 面でないか、測っていない形か、読み書きできなければ `Halt`。
pub fn get_display_mode_list(mut machine: Machine<'_>, (this, format, flags, count, out): (ComObject, DxgiFormat, Flags, Va, Va)) -> Result<Answer, Halt> {
    face_of(machine.objects, this)?;
    let found = listing(Listed { format: format.0, flags: flags.0 }).map_err(|unmeasured| match unmeasured {
        Unmeasured::Flags => Halt::Refused(D3d11CoreCase::ModeFlags.into()),
        Unmeasured::Format => Halt::Refused(D3d11CoreCase::ModeFormat.into()),
    })?;
    let modes = match found {
        Listing::Invalid => return Ok(Answer::new(INVALID_CALL)),
        Listing::Full => descriptions(machine.sizes, Rate(machine.refresh), format.0),
        Listing::Empty => Vec::new(),
    };
    if count.get() == 0 {
        return Ok(Answer::new(INVALID_CALL));
    }
    let total = u32::try_from(modes.len()).map_err(|_| missing("画面の設定の数"))?;
    let room = if out.get() == 0 {
        None
    } else {
        let [room] = machine.guest.words(count)?;
        Some(room)
    };
    let (count_out, enough) = written(total, room);
    if room.is_some() {
        let taken = usize::try_from(count_out).map_err(|_| missing("画面の設定の数"))?;
        let words: Vec<u32> = modes.into_iter().take(taken).flatten().collect();
        machine.guest.write_words(out, &words)?;
    }
    machine.guest.write(count, &count_out.to_le_bytes())?;
    Ok(Answer::new(if enough { 0 } else { MORE_DATA }))
}
