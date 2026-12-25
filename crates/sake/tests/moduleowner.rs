//! Windows 実測のモジュール検索 (アドレスで引き、参照数を変えない)。実物の EXE と DLL を読み込む。

use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Arguments, Library, Options, Program};
use sake_runner::Runner;
use sake_testkit::{CAPTURE_OWNER_IMAGE, MODULEOWNER, MODULEOWNER_GOLDEN};
use sake_windows::Run;
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::{Failure, Wasmi};

#[test]
fn measured_owner_results_match_windows() -> Result<(), Failure> {
    let libraries = [Library { name: "capture_owner_image.dll", bytes: CAPTURE_OWNER_IMAGE.into() }];
    let boundary = MODULEOWNER_GOLDEN.split_inclusive(|&byte| byte == b'\n').take(3).map(<[u8]>::len).sum();
    let (mapped, private) = MODULEOWNER_GOLDEN.split_at(boundary);
    assert!(!mapped.is_empty() && !private.is_empty());
    for (arguments, stdout) in [("h", mapped), ("p", private), ("", MODULEOWNER_GOLDEN)] {
        let program = Program::exe(MODULEOWNER).with_libraries(&libraries).with_arguments(Arguments::new(arguments).unwrap());
        let mut host = FakeHost::new(Behavior::default());
        let reference = host.run(program, Options::default());
        assert_eq!(reference.end, End::Exited { code: 42, exception: None }, "{arguments:?}");
        assert_eq!(host.stdout(), stdout, "{arguments:?}");
        assert!(host.stderr().is_empty());
        assert_eq!(host.open_files(), 0);
        for profile in [TargetProfile::BASELINE, TargetProfile::OPTIMIZED_AT_ONCE] {
            let mut translated = FakeHost::new(Behavior::default());
            let mut translator = sake_jit::Jit(Translator::new(Wasmi::new()?, profile, Limits::DEFAULT));
            assert_eq!(translator.run_on(&mut translated, &mut sake_windows::All::default(), program, Options::default()), reference, "{arguments:?} {profile:?}");
            assert_eq!(translated.seen(), host.seen(), "{arguments:?} {profile:?}");
            let stats = translator.stats();
            assert!(stats.compiled > 0, "{stats:?}");
            if profile == TargetProfile::OPTIMIZED_AT_ONCE {
                assert!(stats.optimized_steps > 0, "{stats:?}");
            }
        }
    }
    Ok(())
}
