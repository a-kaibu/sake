//! x64 のプログラム (PE32+): 縦断シナリオ (`guest/x64call.c`) とヒープ・錠・スレッドのシナリオ
//! (`guest/x64locks.c`、tests/guests.rs が動かす) が表の全ての関数を呼ぶことと、32 ビットの関数へ写せない使い方・表に無い関数・
//! 4 GiB より上の番地 (`guest/x64stop.c`) が、名前のある理由で止まり、誰も受けない例外がプロセスを番号で終えること。

use sake::end::{Detail, End, Exception, Touch, Unsupported, Violation};
use sake::run::{Arguments, Options, Program};
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::{X64CALL, X64CALL_EXIT, X64CALL_GOLDEN, X64STOP};
use sake_windows::Run;
use sake_win64::types::Lost;

#[path = "common/scenario.rs"]
mod scenario;

/// `guest/x64stop.c` に `what` を行わせた終わり方。
fn stop(what: &str) -> Option<End> {
    Some(FakeHost::new(Behavior::default()).run(Program::exe(X64STOP).with_arguments(Arguments::new(what)?), Options::default()).end)
}

/// `what` が起こして誰も受けず、プロセスを番号で終えた例外。
fn unhandled(what: &str) -> Option<Exception> {
    let End::Exited { code, exception: Some(exception) } = stop(what)? else { return None };
    (code == exception.code).then_some(exception)
}

/// `what` が止まった扱わない命令。
fn unknown(what: &str) -> Option<Vec<u8>> {
    let End::Unsupported(Unsupported::Instruction { eip: _, bytes }) = stop(what)? else { return None };
    Some(bytes)
}

#[test]
fn every_listed_function_is_called() {
    assert_eq!(scenario::matches_windows(X64CALL, X64CALL_GOLDEN, X64CALL_EXIT, Behavior::default()), Ok(()));
    let sources = [include_str!("../../../guest/x64call.c"), include_str!("../../../guest/x64bcrypt.c"), include_str!("../../../guest/x64expand.c"), include_str!("../../../guest/x64gui.c"), include_str!("../../../guest/x64guid.c"), include_str!("../../../guest/x64more.c"), include_str!("../../../guest/x64user.c"), include_str!("../../../guest/x64system.c"), include_str!("../../../guest/x64window.c"), include_str!("../../../guest/x64longs.c"), include_str!("../../../guest/x64files.c"), include_str!("../../../guest/x64fls.c"), include_str!("../../../guest/x64locks.c"), include_str!("../../../guest/x64overlap.c"), include_str!("../../../guest/x64proc.c"), include_str!("../../../guest/x64text.c"), include_str!("../../../guest/x64stack.c"), include_str!("../../../guest/userenv.c"), include_str!("../../../guest/threadname.c"), include_str!("../../../guest/prng.c"), include_str!("../../../guest/ntio.c"), include_str!("../../../guest/computernameex.c"), include_str!("../../../guest/pipename.c"), include_str!("../../../guest/x64mapping.c"), include_str!("../../../guest/x64tls.c"), include_str!("../../../guest/x64vectored.c"), include_str!("../../../guest/out.h"), include_str!("../../../guest/x64load.c"), include_str!("../../../guest/x64shell.c"), include_str!("../../../guest/crt/msvcrt/env.c"), include_str!("../../../guest/crt/msvcrt/files.c"), include_str!("../../../guest/crt/msvcrt/folder.c"), include_str!("../../../guest/crt/msvcrt/startup.c"), include_str!("../../../guest/crt/msvcrt/time.c"), include_str!("../../../guest/crt/msvcrt/tmpnam.c"), include_str!("../../../guest/lpix.c"), include_str!("../../../guest/x64draw.c")];
    for line in include_str!("../src/win/win64/apis.tsv").lines() {
        let mut columns = line.split('\t');
        let (module, name) = (columns.next().unwrap(), columns.next().unwrap());
        // sake の口は、x64 の kernelbase.dll だけが呼ぶ。
        let called = module == "sake" || sources.iter().any(|text| text.lines().any(|line| !line.starts_with("IMPORT") && line.contains(&format!("{name}("))));
        assert!(called, "x64 のどのゲストも {name} を呼ばない");
    }
}

#[test]
fn what_is_not_listed_is_named() {
    assert_eq!(stop("u"), Some(End::Unsupported(Unsupported::Import { module: "kernel32.dll".into(), symbol: "SetHandleCount".into() })));
}

#[test]
fn what_does_not_fit_is_named() {
    assert_eq!(stop("l"), Some(End::Unsupported(Unsupported::Wide { api: "VirtualAlloc", lost: Lost::Large(0x1_4000_0000) })));
}

#[test]
fn an_exception_in_x64_code_ends_the_process() {
    let touched = |addr, access| Detail::Access(Violation { addr, access });
    let read = unhandled("r").unwrap();
    assert_eq!((read.code, read.detail), (0xC000_0005, touched(0x10, Touch::Read)));
    let divided = unhandled("d").unwrap();
    assert_eq!((divided.code, divided.detail), (0xC000_0094, Detail::Plain));
    assert!(matches!(stop("h"), Some(End::Unsupported(Unsupported::WideAddress { rip: 0x1_0000..0x1_0000_0000, addr: 0x1_0000_0010 }))));
    assert_eq!(unhandled("x"), Some(Exception { code: 0xC000_0005, eip: 0x20, detail: touched(0x20, Touch::Execute) }));
}

/// 32 ビットの関数の中の例外は、その中のハンドラが受ける。入口の戻り先へ戻ると、EAX がプロセスの終了コードになる。
#[test]
fn a_handler_inside_a_function_and_the_return_of_the_entry() {
    assert_eq!(stop("i"), Some(End::Exited { code: 3, exception: None }));
    assert_eq!(stop("-"), Some(End::Exited { code: 77, exception: None }));
}

#[test]
fn an_unknown_instruction_is_named() {
    assert_eq!(unknown("s"), Some(vec![0x0F, 0x05]));
    assert!(unknown("v").unwrap().starts_with(&[0xC5, 0xF8, 0x77]));
}
