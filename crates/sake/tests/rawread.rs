//! i386 の msvcrt _read。実機で許可した数値と順を投影した出力を、四つの独立した実行と照合する。

use sake::end::End;
use sake::host::fake::Behavior;
use sake::run::{Arguments, Options, Program};
use sake_testkit::{RAWREAD, RAWREAD_EXIT, RAWREAD_GOLDEN};
use sake_wasm::{TargetProfile, dispatch::Limits};

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[test]
fn direct_regular_read_matches_native_modes() {
    let mut rows = RAWREAD_GOLDEN.split_inclusive(|&byte| byte == b'\n');
    for (mode, count) in [("b", 12), ("t", 11), ("w", 5), ("c", 5)] {
        let expected: Vec<u8> = rows.by_ref().take(count).flatten().copied().collect();
        assert_eq!(expected.split_inclusive(|&byte| byte == b'\n').count(), count);
        let program = Program::exe(RAWREAD).with_arguments(Arguments::new(mode).unwrap());
        let behavior = Behavior::default();
        let options = Options::default();
        let (outcome, seen, _) = translate::same(program, behavior, options, Limits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: RAWREAD_EXIT, exception: None }, "{mode:?}");
        assert_eq!(seen.stdout, expected, "{mode:?}");
        assert!(seen.stderr.is_empty() && seen.open.is_empty(), "{mode:?}");
        let mut optimized = translate::jit(TargetProfile::OPTIMIZED_AT_ONCE, Limits::DEFAULT);
        assert_eq!(translate::execute(program, behavior, options, &mut optimized), (outcome, seen), "{mode:?}");
        assert!(optimized.stats().optimized_steps > 0, "{mode:?}");
    }
    assert_eq!(rows.next(), None);
}
