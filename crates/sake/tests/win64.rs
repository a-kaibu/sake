//! x64 のプログラム (PE32+): 縦断シナリオ (`guest/x64call.c`) が表の全ての関数を呼ぶことと、32 ビットの関数へ写せない使い方・表に無い関数・
//! 誰も受けない例外 (`guest/x64stop.c`) が、名前のある理由で止まること。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod tests {
    use sake::end::{Detail, End, Exception, Touch, Unsupported, Violation};
    use sake::run::{Arguments, Options, Program};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{X64CALL, X64CALL_EXIT, X64CALL_GOLDEN, X64STOP};
    use sake_win64::types::Lost;

    /// `guest/x64stop.c` に `what` を行わせた終わり方。
    fn stop(what: &str) -> End {
        FakeHost::new(Behavior::default()).run(Program::exe(X64STOP).with_arguments(Arguments::new(what).unwrap()), Options::default()).end
    }

    fn unhandled(what: &str) -> Exception {
        match stop(what) {
            End::Unsupported(Unsupported::WideException(exception)) => exception,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_listed_function_is_called() {
        assert_eq!(super::scenario::matches_windows(X64CALL, X64CALL_GOLDEN, X64CALL_EXIT, Behavior::default()), Ok(()));
        for line in include_str!("../src/win/win64/apis.tsv").lines() {
            let name = line.split('\t').nth(1).unwrap();
            let called = [include_str!("../../../guest/x64call.c"), include_str!("../../../guest/out.h")].iter().any(|text| text.lines().any(|line| !line.starts_with("IMPORT") && line.contains(&format!("{name}("))));
            assert!(called, "guest/x64call.c が {name} を呼ばない");
        }
    }

    #[test]
    fn what_is_not_listed_is_named() {
        assert_eq!(stop("u"), End::Unsupported(Unsupported::Import { module: "kernel32.dll".into(), symbol: "GetNativeSystemInfo".into() }));
    }

    #[test]
    fn what_does_not_fit_is_named() {
        assert_eq!(stop("l"), End::Unsupported(Unsupported::Wide { api: "VirtualAlloc", lost: Lost::Large(0x1_4000_0000) }));
        assert_eq!(stop("k"), End::Unsupported(Unsupported::Wide { api: "WriteFile", lost: Lost::Kept }));
    }

    #[test]
    fn an_exception_in_x64_code_is_named() {
        let touched = |addr, access| Detail::Access(Violation { addr, access });
        let read = unhandled("r");
        assert_eq!((read.code, read.detail), (0xC000_0005, touched(0x10, Touch::Read)));
        let divided = unhandled("d");
        assert_eq!((divided.code, divided.detail), (0xC000_0094, Detail::Plain));
        assert_eq!(unhandled("x"), Exception { code: 0xC000_0005, eip: 0x20, detail: touched(0x20, Touch::Execute) });
    }

    /// 32 ビットの関数の中の例外は、その中のハンドラが受ける。入口の戻り先へ戻ると、EAX がプロセスの終了コードになる。
    #[test]
    fn a_handler_inside_a_function_and_the_return_of_the_entry() {
        assert_eq!(stop("i"), End::Exited { code: 3, exception: None });
        assert_eq!(stop("-"), End::Exited { code: 77, exception: None });
    }
}
