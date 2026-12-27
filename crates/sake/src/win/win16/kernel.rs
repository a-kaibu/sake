//! KERNEL の関数と DOS の割り込み。

use sake_win16::far::{self, FarPointer, Linear, LowWord, low_word, with_low_word};
use kome::ThreadId;
use crate::win::kernel32::clock::local_words;
use sake_cpu::Reg;
use sake_cpu::segmented::SegReg;
use sake_win16::heap::{Resized, Wanted};
use sake_win16::module::Named;
use super::cases::Win16Case;
use crate::win::api::unsupported;

use sake_num::{OrAbsent as _, Absent};
use super::gate::{Api16, Call, Call16, Handler16, Reply16};
use super::outside;
use super::thunk::{Outcome, Param};
use crate::end::{End, Unsupported};
use crate::win::api::Dll::Kernel32;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// 番地でない入口の値。
///
/// # 契約
/// - 拒む: 値の入口でなければ `None`
/// - 後: セレクターの刻み (`__AHSHIFT`・`__AHINCR`) と CPU の旗 (`__WINFLAGS`) @test(sake::win16 the_global_heap_hands_out_selectors)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn constant(module: &str, name: &str) -> Option<u16> {
    match (module, name) {
        ("KERNEL", "__AHSHIFT") => Some(3),
        ("KERNEL", "__AHINCR") => Some(8),
        // 保護モード、80486、エンハンスドモード、ページング、浮動小数点の CPU。
        ("KERNEL", "__WINFLAGS") => Some(0x0001 | 0x0008 | 0x0020 | 0x0400 | 0x0800),
        _ => None,
    }
}

/// 環境の写しの far ポインター (PSP の 0x2C のセレクター)。
///
/// # 契約
/// - 拒む: PSP を読めなければ `End`
/// - 後: 上位が環境のセレクター、下位が 0 @test(sake::win16gui resources_are_loaded_into_global_blocks)
/// - 変える: env
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn dos_environment(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let psp = win.task(call.thread)?.psp;
    let at = win.far(FarPointer { selector: psp, offset: 0x2C }.to_u32())?;
    let bytes = super::layout::bytes16(win, env, crate::guest::Va::new(at), 2)?;
    let [low, high] = bytes[..] else { return Err(state("環境のセレクター")) };
    Ok(Reply16::Return(FarPointer { selector: u16::from_le_bytes([low, high]), offset: 0 }.to_u32()))
}

/// 実行ファイルのモジュールのハンドル。読み込んでいないモジュールは 0。
///
/// # 契約
/// - 拒む: システムの DLL の名前、読めない名前なら `End`
/// - 後: 上位の語が 0 の引数は実体かモジュールのハンドル、他は名前 ([`sake_win16::module::Module::named`]) で引く @test(sake::win16gui a_module_is_found_by_its_name)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn module_handle(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [asked] = call.args[..] else { return Err(state("引数の数")) };
    let system = win.win16.running()?;
    let handle = system.module.handle;
    let found = if let Ok(number) = u16::try_from(asked) {
        number == handle || number == system.instance
    } else {
        let name = string16(win, env, asked)?;
        match win.win16.running()?.module.named(&name) {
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
    own!("LOADRESOURCE", &[Instance, Word], super::resload::load),
    own!("LOCKRESOURCE", &[Word], global_lock),
    own!("FREERESOURCE", &[Word], super::resload::free),
    thunk("GETMODULEFILENAME", &[Instance, Far, Int], "GetModuleFileNameA"),
    own!("GETMODULEHANDLE", &[Long], module_handle),
    own!("GETWINFLAGS", &[], |_, _, _| Ok(Reply16::Return(constant("KERNEL", "__WINFLAGS").map(u32::from).ok_or(state("__WINFLAGS"))?))),
    own!("GETDOSENVIRONMENT", &[], dos_environment),
    // 空きの最も大きい塊のバイト数 (実機未確認)。
    own!("GLOBALCOMPACT", &[Long], |_, _, _| Ok(Reply16::Return(0x00F0_0000))),
    own!("GETVERSION", &[], |_, _, _| Ok(Reply16::Return(0x0500_0A03))),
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
    own!("LOCKSEGMENT", &[Word], |win, _, call| segment_lock(win, call)),
    own!("UNLOCKSEGMENT", &[Word], |win, _, call| segment_lock(win, call)),
    own!("WAITEVENT", &[Word], |_, _, _| Ok(Reply16::Return(1))),
    own!("LSTRCPY", &[Long, Long], lstrcpy),
    own!("LSTRLEN", &[Long], lstrlen),
    own!("INITTASK", &[], init_task),
    own!("DOS3CALL", &[], |win, env, call| dos(win, env, call.thread)),
    thunk("GETPRIVATEPROFILESTRING", &[Far, Far, Far, Far, Word, Far], "GetPrivateProfileStringA"),
    thunk("WRITEPRIVATEPROFILESTRING", &[Far, Far, Far, Far], "WritePrivateProfileStringA"),
    thunk("GETPRIVATEPROFILEINT", &[Far, Far, Int, Far], "GetPrivateProfileIntA"),
    thunk("OUTPUTDEBUGSTRING", &[Far], "OutputDebugStringA"),
    // 手続きの呼び出しは自動データを AX で渡すので、手続きの番地をそのまま返す。
    own!("MAKEPROCINSTANCE", &[Long, Instance], |_, _, call| Ok(Reply16::Return(call.args.first().copied().ok_or(state("引数の数"))?))),
    own!("FREEPROCINSTANCE", &[Long], |_, _, _| Ok(Reply16::Keep)),
];

/// `module` の関数 `name`。
///
/// # 契約
/// - 拒む: 実装していなければ `None`
/// - 後: その関数の行 @test(sake::win16 what_is_not_listed_is_named)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn find(module: &str, name: &str) -> Option<&'static Api16> {
    [KERNEL, super::user::USER, super::gdi::GDI, super::win87em::WIN87EM].into_iter().flatten().find(|api| api.module == module && api.name == name)
}

/// コマンド行 (ANSI) の、実行ファイルの名前の後 (空白から)。二バイトの字の二つ目に `"` と空白は現れない。
///
/// # 契約
/// - 後: 実行ファイルの名前の後の、空白から始まる 126 バイトまで @test(sake::win16 a_task_starts_with_its_registers)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn arguments(command: &[u8]) -> Vec<u8> {
    let (body, end, skipped) = command.strip_prefix(b"\"").map(|quoted| (quoted, b'"', 1)).absent(Absent::NotFound, (command, b' ', 0));
    let rest = body.iter().position(|byte| *byte == end).and_then(|at| body.get(at.saturating_add(skipped)..)).absent(Absent::NotFound, &[]);
    rest.iter().take(0x7E).copied().collect()
}

/// レジスタの下位 16 ビットを入れ替える (上位は残る)。
///
/// # 契約
/// - 拒む: 16 ビットのタスクが無ければ `End`
/// - 後: レジスタの下位 16 ビットを入れ替える (上位は残る) @test(sake::win16 a_task_starts_with_its_registers)
/// - 変える: win
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, ThreadId, &[(Reg, u16)]) -> Result<(), End>)]
pub(super) fn set_registers(win: &mut Windows, thread: ThreadId, values: &[(Reg, u16)]) -> Result<(), End> {
    let cpu = &mut win.task(thread)?.cpu.cpu;
    for (reg, value) in values {
        let value = with_low_word(LowWord { register: cpu.reg(*reg), word: *value });
        cpu.set_reg(*reg, value);
    }
    Ok(())
}

/// AX に PSP、BX に引数の位置、CX にスタックの下、DX に表示の仕方、SI に前の実体 0、DI に実体を入れ、自動データの頭にスタックの範囲を書く。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: AX に PSP、BX に引数の位置、CX にスタックの下、DX に表示の仕方、SI に前の実体 0、DI に実体を入れ、自動データの頭にスタックの範囲を書く @test(sake::win16 a_task_starts_with_its_registers)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn init_task(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let process = win.core.process;
    let task = win.task(call.thread)?;
    let (top, bottom) = task.stack;
    let (psp, data, ds) = (task.psp, task.data, task.cpu.segments.ds.base);
    // 自動データの頭の欄: スタックの上、使った所の下、下の端。
    let fields = [top, top, bottom].map(u16::to_le_bytes).concat();
    abi::write_bytes(process, env, crate::guest::Va::new(ds.wrapping_add(0x0A)), &fields).or_fault()?.map_err(|_| outside())?;
    set_registers(win, call.thread, &[(Reg::Eax, psp), (Reg::Ebx, 0x81), (Reg::Ecx, bottom), (Reg::Edx, 1), (Reg::Esi, 0), (Reg::Edi, data)])?;
    Ok(Reply16::Keep)
}

/// far ポインターの、0 で終わる文字列。
///
/// # 契約
/// - 拒む: far ポインターが指す所が無いか、読めないか、64 KiB までに終わらなければ `End`
/// - 後: 終わりの 0 を除いたバイト @test(sake::win16 strings_are_copied_and_formatted)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, u32) -> Result<Vec<u8>, End>)]
pub(super) fn string16(win: &Windows, env: &mut Env<'_>, far: u32) -> Result<Vec<u8>, End> {
    let at = win.linear(far).ok_or_else(outside)?;
    abi::read_c_string(win.core.process, env, at, 0x1_0000).or_fault()?.map_err(|_| outside())?.ok_or_else(outside)
}

/// 終わりの 0 まで写し、書き先の far ポインターを返す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 終わりの 0 まで写し、書き先の far ポインターを返す @test(sake::win16 strings_are_copied_and_formatted)
/// - 変える: env
/// - 失敗: 変えうる env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn lstrcpy(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [to, from] = call.args[..] else { return Err(state("引数の数")) };
    let mut bytes = string16(win, env, from)?;
    bytes.push(0);
    let at = win.linear(to).ok_or_else(outside)?;
    abi::write_bytes(win.core.process, env, at, &bytes).or_fault()?.map_err(|_| outside())?;
    Ok(Reply16::Return(to))
}

/// 終了コードでプロセスを終える。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: 終了コードで終える答え @test(sake::win16 a_task_starts_with_its_registers)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn fatal_exit(_: &mut Windows, _: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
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
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, ThreadId, u16, &[u8]) -> Result<(), End>)]
fn near(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, at: u16, bytes: &[u8]) -> Result<(), End> {
    let data = win.task(thread)?.data;
    let base = win.descriptor(data).ok_or(state("自動データのセレクター"))?.base;
    let at = crate::guest::Va::new(far::linear(Linear { base, offset: u32::from(at) }));
    abi::write_bytes(win.core.process, env, at, bytes).or_fault()?.map_err(|_| state("局所ヒープへ書けない"))
}

/// 同じ値。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `End`
/// - 後: 同じ値 @test(sake::win16 the_local_heap_keeps_its_bytes)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
fn half(value: u32) -> Result<u16, End> {
    u16::try_from(value).map_err(|_| state("16 ビットの引数"))
}

/// 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_alloc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    let movable = flags & MOVEABLE != 0;
    let size = half(size)?;
    let heap = &mut win.task(call.thread)?.heap;
    let Ok(handle) = (if movable { heap.movable(size) } else { heap.fixed(size) }) else { return Ok(Reply16::Return(0)) };
    let at = heap.find(handle).map_err(|_| state("取ったばかりの局所ヒープの塊"))?.at;
    if movable {
        near(win, env, call.thread, handle, &at.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    if let Some(at) = at
        && flags & ZEROINIT != 0
    {
        near(win, env, call.thread, at, &vec![0; usize::from(size)])?;
    }
    Ok(Reply16::Return(u32::from(handle)))
}

/// 中身を残して大きさを変えたハンドル。変えられなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 中身を残して大きさを変えたハンドル。変えられなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_realloc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 {
        return Ok(Reply16::Return(handle));
    }
    let size = half(size)?;
    let task = win.task(call.thread)?;
    let Ok(Ok(Resized { handle, from, to })) = task.heap.resize(half(handle)?, Wanted { size, moveable: flags & MOVEABLE != 0 }) else { return Ok(Reply16::Return(0)) };
    let data = task.data;
    if let (Some(old), Some(new)) = (from.at, to.at)
        && old != new
    {
        let base = win.descriptor(data).ok_or(state("自動データのセレクター"))?.base;
        let bytes = super::layout::bytes16(win, env, crate::guest::Va::new(far::linear(Linear { base, offset: u32::from(old) })), usize::from(from.size.min(to.size)))?;
        near(win, env, call.thread, new, &bytes)?;
    }
    // 動かせる塊のハンドル (4 で割って 2 余る) は、塊の位置を持つ欄を指す。
    if handle % 4 == 2 {
        near(win, env, call.thread, handle, &to.at.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    if let Some(at) = to.at
        && flags & ZEROINIT != 0
        && size > from.size
    {
        near(win, env, call.thread, at.saturating_add(from.size), &vec![0; usize::from(size.saturating_sub(from.size))])?;
    }
    Ok(Reply16::Return(u32::from(handle)))
}

/// 返せれば 0、塊でなければ渡された値。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡された値 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_free(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let freed = win.task(call.thread)?.heap.free(handle).is_ok();
    Ok(Reply16::Return(if freed { 0 } else { u32::from(handle) }))
}

/// 塊の位置。塊でないか捨てた塊なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の位置。塊でないか捨てた塊なら 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_lock(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let found = win.task(call.thread)?.heap.lock(handle);
    Ok(Reply16::Return(match found {
        Ok(found) => found.at.map(u32::from).absent(Absent::Empty, 0),
        Err(sake_win16::heap::Unknown) => 0,
    }))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_unlock(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match win.task(call.thread)?.heap.unlock(handle) {
        Ok(locks) => u32::from(locks),
        Err(sake_win16::heap::Unknown) => 0,
    }))
}

/// 求められた大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 求められた大きさ。塊でなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn local_size(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match win.task(call.thread)?.heap.find(handle) {
        Ok(found) => u32::from(found.size),
        Err(sake_win16::heap::Unknown) => 0,
    }))
}

/// [`Windows::global_take`] の答え。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_take`] の答え @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_alloc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    win.global_take(env, size, flags & MOVEABLE != 0).map(Reply16::Return)
}

/// [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_realloc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 { return Ok(Reply16::Return(handle)) }
    win.global_resize(env, handle, size).map(Reply16::Return)
}

/// 返せれば 0、塊でなければ渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_free(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(if win.global_drop(env, handle)? { 0 } else { handle }))
}

/// 塊の頭の far ポインター。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の頭の far ポインター。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_lock(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    let Some((selector, piece)) = win.win16.system.as_mut().and_then(|system| system.global.find(handle)) else { return Ok(Reply16::Return(0)) };
    if piece.movable { piece.locks = piece.locks.saturating_add(1); }
    Ok(Reply16::Return(FarPointer { selector, offset: 0 }.to_u32()))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_unlock(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    let Some((_, piece)) = win.win16.system.as_mut().and_then(|system| system.global.find(handle)) else { return Ok(Reply16::Return(0)) };
    piece.locks = piece.locks.saturating_sub(1);
    Ok(Reply16::Return(u32::from(piece.locks)))
}

/// 塊の大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の大きさ。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn global_size(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(win.win16.running()?.global.get(handle).map(|piece| piece.size).absent(Absent::NotFound, 0)))
}

/// 保護モードではセグメントは動いてもセレクターが変わらないので、錠は渡したセグメントを返すだけ (0xFFFF は自動データ)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 渡されたセグメント (0xFFFF は自動データ) @test(sake::win16 the_local_heap_keeps_its_bytes)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &Call16) -> Result<Reply16, End>)]
fn segment_lock(win: &mut Windows, call: &Call16) -> Result<Reply16, End> {
    let value = call.only()?;
    Ok(Reply16::Return(if value == 0xFFFF { u32::from(win.task(call.thread)?.data) } else { value }))
}

/// 終わりの 0 を除いた長さ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 終わりの 0 を除いた長さ @test(sake::win16 strings_are_copied_and_formatted)
/// - 変える: env
/// - 失敗: 変えうる env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn lstrlen(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [far] = call.args[..] else { return Err(state("引数の数")) };
    let len = string16(win, env, far)?.len();
    Ok(Reply16::Return(u32::try_from(len).map_err(|_| state("文字列の長さ"))?))
}

/// INT 21h。
///
/// # 契約
/// - 拒む: 扱わない機能と kome の失敗なら `End`
/// - 後: AH = 25h と 35h は割り込みの番地の表、30h は版 5.0、4Ch は終了 @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16 what_is_not_listed_is_named)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, ThreadId) -> Result<Reply16, End>)]
pub(super) fn dos(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply16, End> {
    let ax = low_word(win.task(thread)?.cpu.cpu.reg(Reg::Eax));
    match ax >> 8 {
        0x4C => Ok(Reply16::End(ax & 0xFF)),
        // 割り込みの番地を取る。番地は ES:BX。
        0x35 => {
            let [vector, ..] = ax.to_le_bytes();
            let far = win.win16.running()?.vectors.get(&vector).copied().absent(Absent::NotFound, 0);
            let FarPointer { selector, offset } = FarPointer::from_u32(far);
            let segment = super::world::loaded(SegReg::Es, selector, win.descriptor(selector)).map_err(|_| state("割り込みの番地"))?;
            win.task(thread)?.cpu.segments.es = segment;
            set_registers(win, thread, &[(Reg::Ebx, offset)])?;
            Ok(Reply16::Keep)
        }
        // 割り込みの番地 (DS:DX) を置く。
        0x25 => {
            let cpu = win.task(thread)?.cpu;
            let [low, high, ..] = cpu.cpu.reg(Reg::Edx).to_le_bytes();
            let far = FarPointer { selector: cpu.segments.ds.selector, offset: u16::from_le_bytes([low, high]) }.to_u32();
            let [vector, ..] = ax.to_le_bytes();
            win.win16.running_mut()?.vectors.insert(vector, far);
            Ok(Reply16::Keep)
        }
        // 日付: CX に年、DH に月、DL に日、AL に曜日 (日曜が 0)。
        0x2A => {
            let [year, month, weekday, day, ..] = local_words(env);
            let byte = |word: u16| word.to_le_bytes()[0];
            set_registers(win, thread, &[(Reg::Eax, u16::from_le_bytes([byte(weekday), 0x2A])), (Reg::Ecx, year), (Reg::Edx, u16::from_le_bytes([byte(day), byte(month)]))])?;
            Ok(Reply16::Keep)
        }
        // 時刻: CH に時、CL に分、DH に秒、DL に 100 分の 1 秒。
        0x2C => {
            let [_, _, _, _, hour, minute, second, millisecond] = local_words(env);
            let byte = |word: u16| word.to_le_bytes()[0];
            set_registers(win, thread, &[(Reg::Ecx, u16::from_le_bytes([byte(minute), byte(hour)])), (Reg::Edx, u16::from_le_bytes([byte(millisecond / 10), byte(second)]))])?;
            Ok(Reply16::Keep)
        }
        // DOS の版 5.0。
        0x30 => {
            set_registers(win, thread, &[(Reg::Eax, 0x0005), (Reg::Ebx, 0), (Reg::Ecx, 0)])?;
            Ok(Reply16::Keep)
        }
        _ => Err(End::Unsupported(Unsupported::Interrupt(0x21))),
    }
}
