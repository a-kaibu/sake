//! KERNEL の関数と DOS の割り込み。

mod heap;

use heap::{global_alloc, global_free, global_lock, global_realloc, global_size, global_unlock, local_alloc, local_free, local_lock, local_realloc, local_size, local_unlock, segment_lock};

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
use sake_win16::module::Named;
use sake_win16_core::program::{constant, environment_at};
use sake_win16_core::records::Clock;
use sake_win16_core::segment::loaded;

use crate::gate::{Api16, Call, Call16, Handler16, Reply16};
use crate::thunk::{Outcome, Param};
use crate::{guest, loads};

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
