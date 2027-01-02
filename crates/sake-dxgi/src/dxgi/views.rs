//! 処理の関数に渡す、状態の借用。

use sake_d3d11_core::object::polling::Polling;
use sake_kernel32::clock::PERFORMANCE_FREQUENCY;
use sake_d3d11_core::object::offering::Offering;
use sake_d3d11_core::object::unknown::Unknown;
use sake_d3d11_core::object::binding::Binding;
use sake_d3d11_core::object::creating::Creating;
use sake_d3d11_core::object::linking::Linking;
use sake::win::ctx::Ctx;
use sake_d3d11_core::object::machine::Machine;
use sake_d3d11_core::object::locking::Locking;
use sake_d3d11_core::object::sharing::Sharing;
use sake_d3d11_core::object::swapping::Swapping;
use sake_d3d11_core::object::storing::Storing;
use sake_d3d11_core::object::watching::Watching;
use sake_gdi32::windowed::refresh::FREQUENCY;
use sake_d3d11_core::object::chain::showing::Presenter;
use sake_kernel32::memstatus::PHYSICAL_LIMIT;
use sake_user32::display::SIZES;
use sake_user32::monitors::PRIMARY;
use sake_d3d11_core::lives::Objects;
use sake_d3d11_core::object::Kind;
use sake_d3d11_core::object::context::Contexts;
use sake_d3d11_core::object::describing::Described;
use sake_winapi::guest::Guest;

use super::Dxgi;

/// オブジェクトの表とゲストのメモリ。
pub(crate) fn described<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Described<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Described { objects: &dll.objects, guest: Guest::new(env, process) }
}

/// 書き換えるオブジェクトの表。
pub(crate) fn objects<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> &'a mut Objects<Kind> {
    &mut ctx.dll_mut().objects
}

/// 文脈の状態の方法の、オブジェクトの表と捨てる文脈とゲストのメモリ。
pub(crate) fn contexts<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Contexts<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Contexts { objects: &mut dll.objects, discarded: &mut dll.discarded, guest: Guest::new(env, process) }
}

/// 作る方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn creating<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Creating<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Creating { objects: &dll.objects, guest: Guest::new(env, process) }
}

/// インスタンスを作る方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn linking<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Linking<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Linking { objects: &mut dll.objects, guest: Guest::new(env, process) }
}

/// 口の操作の、オブジェクトの表と錠とゲストのメモリ。
pub(crate) fn binding<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Binding<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Binding { objects: &mut dll.objects, discarded: &mut dll.discarded, mutexes: &dll.mutexes, guest: Guest::new(env, process) }
}

/// IUnknown と付けるデータの方法の、オブジェクトの表と後で手放すものとゲストのメモリ。
pub(crate) fn unknown<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Unknown<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Unknown { objects: &mut dll.objects, farewells: &mut dll.farewells, guest: Guest::new(env, process) }
}

/// 資源の並びの方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn offering<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Offering<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Offering { objects: &mut dll.objects, guest: Guest::new(env, process) }
}

/// 答えの受け取りの方法の、オブジェクトの表と時刻の周波数とゲストのメモリ。
pub(crate) fn polling<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Polling<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Polling { objects: &dll.objects, frequency: PERFORMANCE_FREQUENCY, guest: Guest::new(env, process) }
}

/// アダプタと出力の方法の、オブジェクトの表と機械の画面と物理のメモリ。
///
/// 共有のメモリは物理のメモリの半分 (物理のメモリの半分は 32 ビットに収まらないので、上限の値)。
pub(crate) fn machine<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Machine<'a> {
    let screen = super::needs::screen(ctx);
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Machine { objects: &dll.objects, guest: Guest::new(env, process), screen: [screen.left, screen.top, screen.right, screen.bottom], sizes: &SIZES, refresh: FREQUENCY, primary: PRIMARY, shared: PHYSICAL_LIMIT }
}

/// 知らせの登録と窓との関係の方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn watching<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Watching<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Watching { objects: &mut dll.objects, guest: Guest::new(env, process) }
}

/// Present の状態。時刻は今、画面の更新の速さは gdi32 の画面と同じ。
pub(crate) fn presenting<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Presenter<'a> {
    let now = ctx.now();
    Presenter { watching: watching(ctx), now, refresh: FREQUENCY }
}

/// 開いた番の読み書きの方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn storing<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Storing<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Storing { objects: &mut dll.objects, guest: Guest::new(env, process) }
}

/// 共有の資源の方法の、オブジェクトの表と渡したハンドルとカーネルのハンドルとゲストのメモリ。
pub(crate) fn sharing<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Sharing<'a> {
    let process = ctx.process();
    let (dll, _, core, env) = ctx.layers();
    Sharing { objects: &mut dll.objects, shared: &mut dll.shared, shares: &mut dll.shares, handles: &core.handles, code_page: core.code_page, guest: Guest::new(env, process) }
}

/// 状態の物の方法の、オブジェクトの表とゲストのメモリ。
pub(crate) fn swapping<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Swapping<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Swapping { objects: &mut dll.objects, guest: Guest::new(env, process) }
}

/// 錠の方法の、オブジェクトの表と錠と待つスレッドと呼んだスレッド。
pub(crate) fn locking<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Locking<'a> {
    let thread = ctx.thread();
    let dll = ctx.dll_mut();
    Locking { objects: &mut dll.objects, discarded: &mut dll.discarded, mutexes: &mut dll.mutexes, acquiring: &mut dll.acquiring, entering: &mut dll.entering, thread }
}
