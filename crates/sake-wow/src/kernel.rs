//! KERNEL の関数と DOS の割り込み。

use sake::end::{End, Unsupported};
use sake::guest::Va;
use sake::win::api::Dll::Kernel32;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::clock::local_words;
use sake::win::state;
use sake::win::win16::Win16;
use sake_cpu::Reg;
use sake_cpu::segmented::SegReg;
use sake_num::{Absent, OrAbsent as _};
use sake_win16::far::FarPointer;
use sake_win16::heap::{Unknown, Wanted};
use sake_win16::module::Named;
use sake_win16_core::local::Settled;
use sake_win16_core::program::{constant, environment_at};
use sake_win16_core::records::Clock;
use sake_win16_core::segment::loaded;

use crate::gate::{Api16, Call, Call16, Handler16, Reply16};
use crate::thunk::{Outcome, Param};
use crate::{blocks, guest, loads};

/// 環境の写しの far ポインター (PSP の 0x2C のセレクター)。
///
/// # 契約
/// - 拒む: PSP を読めなければ `End`
/// - 後: 上位が環境のセレクター、下位が 0 @test(sake::win16gui resources_are_loaded_into_global_blocks)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn dos_environment(ctx: &mut Ctx<'_, '_, Win16>, _: &Call16) -> Result<Reply16, End> {
    let psp = guest::task(ctx)?.psp;
    let at = guest::linear(ctx, environment_at(psp).to_u32())?;
    let selector = u16::from_le_bytes(guest::array(ctx, at)?);
    Ok(Reply16::Return(FarPointer { selector, offset: 0 }.to_u32()))
}

/// 実行ファイルのモジュールのハンドル。読み込んでいないモジュールは 0。
///
/// # 契約
/// - 拒む: システムの DLL の名前、読めない名前なら `End`
/// - 後: 上位の語が 0 の引数は実体かモジュールのハンドル、他は名前 ([`sake_win16::module::Module::named`]) で引く @test(sake::win16gui a_module_is_found_by_its_name)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn module_handle(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [asked] = call.args[..] else { return Err(state("引数の数")) };
    let system = ctx.dll_mut().running()?;
    let handle = system.module.handle;
    let found = if let Ok(number) = u16::try_from(asked) {
        number == handle || number == system.instance
    } else {
        let name = guest::string16(ctx, asked)?;
        match ctx.dll_mut().running()?.module.named(&name) {
            Named::Own => true,
            Named::Absent => false,
            Named::System => return Err(unsupported("GetModuleHandle", Win16Case::SystemModule)),
        }
    };
    Ok(Reply16::Return(if found { u32::from(handle) } else { 0 }))
}

/// `$call` が処理する KERNEL の行。
macro_rules! own {
    ($name:literal, $params:expr, $call:expr) => {
        Api16 { module: "KERNEL", name: $name, params: $params, call: Call::Own(Handler16($call)) }
    };
}

/// 引数の幅だけを変えて kernel32 の `to` を呼ぶ行。
const fn thunk(name: &'static str, params: &'static [Param], to: &'static str) -> Api16 {
    Api16 { module: "KERNEL", name, params, call: Call::Thunk { dll: Kernel32, name: to, answer: Outcome::Plain } }
}

use Param::{Far, Instance, Int, Long, Resource, Word};

/// 関数の表。
static KERNEL: &[Api16] = &[
    own!("FATALEXIT", &[Int], fatal_exit),
    // Windows 3.10 (下位の語) と DOS 5.00 (上位の語) (実機未確認: 16 ビットの Windows の実機が無い)。
    Api16 { module: "KERNEL", name: "FINDRESOURCE", params: &[Instance, Resource, Resource], call: Call::Thunk { dll: Kernel32, name: "FindResourceA", answer: Outcome::Handle } },
    own!("LOADRESOURCE", &[Instance, Word], loads::load),
    own!("LOCKRESOURCE", &[Word], global_lock),
    own!("FREERESOURCE", &[Word], loads::free),
    thunk("GETMODULEFILENAME", &[Instance, Far, Int], "GetModuleFileNameA"),
    own!("GETMODULEHANDLE", &[Long], module_handle),
    own!("GETWINFLAGS", &[], |_, _| Ok(Reply16::Return(constant("KERNEL", "__WINFLAGS").map(u32::from).ok_or(state("__WINFLAGS"))?))),
    own!("GETDOSENVIRONMENT", &[], dos_environment),
    // 空きの最も大きい塊のバイト数 (実機未確認)。
    own!("GLOBALCOMPACT", &[Long], |_, _| Ok(Reply16::Return(0x00F0_0000))),
    own!("GETVERSION", &[], |_, _| Ok(Reply16::Return(0x0500_0A03))),
    own!("LOCALALLOC", &[Word, Word], local_alloc),
    own!("LOCALREALLOC", &[Word, Word, Word], local_realloc),
    own!("LOCALFREE", &[Word], local_free),
    own!("LOCALLOCK", &[Word], local_lock),
    own!("LOCALUNLOCK", &[Word], local_unlock),
    own!("LOCALSIZE", &[Word], local_size),
    own!("GLOBALALLOC", &[Word, Long], global_alloc),
    own!("GLOBALREALLOC", &[Word, Long, Word], global_realloc),
    own!("GLOBALFREE", &[Word], global_free),
    own!("GLOBALLOCK", &[Word], global_lock),
    own!("GLOBALUNLOCK", &[Word], global_unlock),
    own!("GLOBALSIZE", &[Word], global_size),
    own!("LOCKSEGMENT", &[Word], segment_lock),
    own!("UNLOCKSEGMENT", &[Word], segment_lock),
    own!("WAITEVENT", &[Word], |_, _| Ok(Reply16::Return(1))),
    own!("LSTRCPY", &[Long, Long], lstrcpy),
    own!("LSTRLEN", &[Long], lstrlen),
    own!("INITTASK", &[], init_task),
    own!("DOS3CALL", &[], |ctx, _| dos(ctx)),
    thunk("GETPRIVATEPROFILESTRING", &[Far, Far, Far, Far, Word, Far], "GetPrivateProfileStringA"),
    thunk("WRITEPRIVATEPROFILESTRING", &[Far, Far, Far, Far], "WritePrivateProfileStringA"),
    thunk("GETPRIVATEPROFILEINT", &[Far, Far, Int, Far], "GetPrivateProfileIntA"),
    thunk("OUTPUTDEBUGSTRING", &[Far], "OutputDebugStringA"),
    // 手続きの呼び出しは自動データを AX で渡すので、手続きの番地をそのまま返す。
    own!("MAKEPROCINSTANCE", &[Long, Instance], |_, call| Ok(Reply16::Return(call.args.first().copied().ok_or(state("引数の数"))?))),
    own!("FREEPROCINSTANCE", &[Long], |_, _| Ok(Reply16::Keep)),
];

/// `module` の関数 `name`。
///
/// # 契約
/// - 拒む: 実装していなければ `None`
/// - 後: その関数の行 @test(sake::win16 what_is_not_listed_is_named)
pub(crate) fn find(module: &str, name: &str) -> Option<&'static Api16> {
    [KERNEL, crate::user::USER, crate::gdi::GDI, crate::win87em::WIN87EM].into_iter().flatten().find(|api| api.module == module && api.name == name)
}

/// AX に PSP、BX に引数の位置、CX にスタックの下、DX に表示の仕方、SI に前の実体 0、DI に実体を入れ、自動データの頭にスタックの範囲を書く。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: AX に PSP、BX に引数の位置、CX にスタックの下、DX に表示の仕方、SI に前の実体 0、DI に実体を入れ、自動データの頭にスタックの範囲を書く @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn init_task(ctx: &mut Ctx<'_, '_, Win16>, _: &Call16) -> Result<Reply16, End> {
    let task = guest::task(ctx)?;
    let (top, bottom) = task.stack;
    let ds = Va::new(task.cpu.segments.ds.base);
    task.set_registers(&[(Reg::Eax, task.psp), (Reg::Ebx, 0x81), (Reg::Ecx, bottom), (Reg::Edx, 1), (Reg::Esi, 0), (Reg::Edi, task.data)]);
    // 自動データの頭の欄: スタックの上、使った所の下、下の端。
    let fields = [top, top, bottom].map(u16::to_le_bytes).concat();
    guest::put(ctx, ds.wrapping_add(0x0A), &fields)?;
    Ok(Reply16::Keep)
}

/// 終わりの 0 まで写し、書き先の far ポインターを返す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 終わりの 0 まで写し、書き先の far ポインターを返す @test(sake::win16 strings_are_copied_and_formatted)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn lstrcpy(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [to, from] = call.args[..] else { return Err(state("引数の数")) };
    let mut bytes = guest::string16(ctx, from)?;
    bytes.push(0);
    let at = guest::linear(ctx, to)?;
    guest::put(ctx, at, &bytes)?;
    Ok(Reply16::Return(to))
}

/// 終了コードでプロセスを終える。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: 終了コードで終える答え @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn fatal_exit(_: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let code = call.only()?;
    Ok(Reply16::End(code))
}

/// 動かせる塊 (`LMEM_MOVEABLE`・`GMEM_MOVEABLE`)
const MOVEABLE: u32 = 0x0002;
/// 0 で埋める (`LMEM_ZEROINIT`・`GMEM_ZEROINIT`)
const ZEROINIT: u32 = 0x0040;
/// 大きさは変えず、旗だけを変える (`LMEM_MODIFY`・`GMEM_MODIFY`)
const MODIFY: u32 = 0x0080;

/// 自動データの位置 `at` へ書く。
///
/// # 契約
/// - 拒む: 自動データの外か書けなければ `End`
/// - 後: 自動データの位置 `at` から `bytes` が並ぶ @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u16, &[u8]) -> Result<(), End>)]
fn near(ctx: &mut Ctx<'_, '_, Win16>, at: u16, bytes: &[u8]) -> Result<(), End> {
    let at = near_at(ctx, at)?;
    guest::put(ctx, at, bytes)
}

/// 自動データの位置 `offset` の番地。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u16) -> Result<Va, End>)]
fn near_at(ctx: &mut Ctx<'_, '_, Win16>, offset: u16) -> Result<Va, End> {
    let selector = guest::task(ctx)?.data;
    guest::linear(ctx, FarPointer { selector, offset }.to_u32())
}

/// 同じ値。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `End`
/// - 後: 同じ値 @test(sake::win16 the_local_heap_keeps_its_bytes)
fn half(value: u32) -> Result<u16, End> {
    u16::try_from(value).map_err(|_| state("16 ビットの引数"))
}

/// 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_alloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    let movable = flags & MOVEABLE != 0;
    let size = half(size)?;
    let heap = &mut guest::task(ctx)?.heap;
    let Ok(handle) = (if movable { heap.movable(size) } else { heap.fixed(size) }) else { return Ok(Reply16::Return(0)) };
    let at = heap.find(handle).map_err(|_| state("取ったばかりの局所ヒープの塊"))?.at;
    if movable {
        near(ctx, handle, &at.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    if let Some(at) = at
        && flags & ZEROINIT != 0
    {
        near(ctx, at, &vec![0; usize::from(size)])?;
    }
    Ok(Reply16::Return(u32::from(handle)))
}

/// 中身を残して大きさを変えたハンドル。変えられなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 中身を残して大きさを変えたハンドル。変えられなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_realloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 {
        return Ok(Reply16::Return(handle));
    }
    let size = half(size)?;
    let task = guest::task(ctx)?;
    let Ok(Ok(resized)) = task.heap.resize(half(handle)?, Wanted { size, moveable: flags & MOVEABLE != 0 }) else { return Ok(Reply16::Return(0)) };
    let Settled { copy, entry, cleared } = Settled::of(resized, flags & ZEROINIT != 0);
    if let Some((old, new)) = copy {
        let from = near_at(ctx, old.at)?;
        let bytes = guest::bytes(ctx, from, usize::from(old.len))?;
        near(ctx, new, &bytes)?;
    }
    if let Some((field, at)) = entry {
        near(ctx, field, &at.to_le_bytes())?;
    }
    if let Some(cleared) = cleared {
        near(ctx, cleared.at, &vec![0; usize::from(cleared.len)])?;
    }
    Ok(Reply16::Return(u32::from(resized.handle)))
}

/// 返せれば 0、塊でなければ渡された値。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡された値 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_free(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let freed = guest::task(ctx)?.heap.free(handle).is_ok();
    Ok(Reply16::Return(if freed { 0 } else { u32::from(handle) }))
}

/// 塊の位置。塊でないか捨てた塊なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の位置。塊でないか捨てた塊なら 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let found = guest::task(ctx)?.heap.lock(handle);
    Ok(Reply16::Return(match found {
        Ok(found) => found.at.map(u32::from).absent(Absent::Empty, 0),
        Err(Unknown) => 0,
    }))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_unlock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match guest::task(ctx)?.heap.unlock(handle) {
        Ok(locks) => u32::from(locks),
        Err(Unknown) => 0,
    }))
}

/// 求められた大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 求められた大きさ。塊でなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn local_size(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match guest::task(ctx)?.heap.find(handle) {
        Ok(found) => u32::from(found.size),
        Err(Unknown) => 0,
    }))
}

/// [`Windows::global_take`] の答え。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_take`] の答え @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_alloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    blocks::take(ctx, size, flags & MOVEABLE != 0).map(Reply16::Return)
}

/// [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_realloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 { return Ok(Reply16::Return(handle)) }
    blocks::resize(ctx, handle, size).map(Reply16::Return)
}

/// 返せれば 0、塊でなければ渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_free(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(if blocks::drop(ctx, handle)? { 0 } else { handle }))
}

/// 塊の頭の far ポインター。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の頭の far ポインター。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.lock(handle).absent(Absent::NotFound, 0)))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_unlock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.unlock(handle).map(u32::from).absent(Absent::NotFound, 0)))
}

/// 塊の大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の大きさ。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn global_size(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.get(handle).map(|piece| piece.size).absent(Absent::NotFound, 0)))
}

/// 保護モードではセグメントは動いてもセレクターが変わらないので、錠は渡したセグメントを返すだけ (0xFFFF は自動データ)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 渡されたセグメント (0xFFFF は自動データ) @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn segment_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let value = call.only()?;
    Ok(Reply16::Return(if value == 0xFFFF { u32::from(guest::task(ctx)?.data) } else { value }))
}

/// 終わりの 0 を除いた長さ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 終わりの 0 を除いた長さ @test(sake::win16 strings_are_copied_and_formatted)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn lstrlen(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [far] = call.args[..] else { return Err(state("引数の数")) };
    let len = guest::string16(ctx, far)?.len();
    Ok(Reply16::Return(u32::try_from(len).map_err(|_| state("文字列の長さ"))?))
}

/// INT 21h。
///
/// # 契約
/// - 拒む: 扱わない機能と kome の失敗なら `End`
/// - 後: AH = 25h と 35h は割り込みの番地の表、30h は版 5.0、4Ch は終了 @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16 what_is_not_listed_is_named)
#[flux_rs::spec(fn(&mut Ctx<Win16>) -> Result<Reply16, End>)]
pub(crate) fn dos(ctx: &mut Ctx<'_, '_, Win16>) -> Result<Reply16, End> {
    let [al, ah, _, _] = guest::task(ctx)?.cpu.cpu.reg(Reg::Eax).to_le_bytes();
    match ah {
        0x4C => Ok(Reply16::End(u32::from(al))),
        // 割り込みの番地を取る。番地は ES:BX。
        0x35 => {
            let far = ctx.dll_mut().running()?.vectors.get(&al).copied().absent(Absent::NotFound, 0);
            let FarPointer { selector, offset } = FarPointer::from_u32(far);
            let descriptor = ctx.dll_mut().running()?.selectors.find(selector);
            let segment = loaded(SegReg::Es, selector, descriptor).map_err(|_| state("割り込みの番地"))?;
            guest::task(ctx)?.cpu.segments.es = segment;
            guest::task(ctx)?.set_registers(&[(Reg::Ebx, offset)]);
            Ok(Reply16::Keep)
        }
        // 割り込みの番地 (DS:DX) を置く。
        0x25 => {
            let cpu = guest::task(ctx)?.cpu;
            let [low, high, ..] = cpu.cpu.reg(Reg::Edx).to_le_bytes();
            let far = FarPointer { selector: cpu.segments.ds.selector, offset: u16::from_le_bytes([low, high]) }.to_u32();
            ctx.dll_mut().running()?.vectors.insert(al, far);
            Ok(Reply16::Keep)
        }
        // 日付: CX に年、DH に月、DL に日、AL に曜日 (日曜が 0)。
        0x2A => {
            let [year, month, weekday, day, ..] = local_words(ctx.env());
            let byte = |word: u16| word.to_le_bytes()[0];
            guest::task(ctx)?.set_registers(&[(Reg::Eax, u16::from_le_bytes([byte(weekday), 0x2A])), (Reg::Ecx, year), (Reg::Edx, u16::from_le_bytes([byte(day), byte(month)]))]);
            Ok(Reply16::Keep)
        }
        // 時刻: CH に時、CL に分、DH に秒、DL に 100 分の 1 秒。
        0x2C => {
            let [_, _, _, _, hour, minute, second, millisecond] = local_words(ctx.env());
            let (cx, dx) = Clock { hour, minute, second, millisecond }.dos();
            guest::task(ctx)?.set_registers(&[(Reg::Ecx, cx), (Reg::Edx, dx)]);
            Ok(Reply16::Keep)
        }
        // DOS の版 5.0。
        0x30 => {
            guest::task(ctx)?.set_registers(&[(Reg::Eax, 0x0005), (Reg::Ebx, 0), (Reg::Ecx, 0)]);
            Ok(Reply16::Keep)
        }
        _ => Err(End::Unsupported(Unsupported::Interrupt(0x21))),
    }
}
