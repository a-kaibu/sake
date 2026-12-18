//! i386 の通常の W クラス。実機との比較は登録と同じ文字種の照会。操作の拒否は別に確かめる。

use sake::end::{End, Unsupported};
use sake::win::cases::{Case, User32Case};
use sake::host::fake::Behavior;
use sake::run::{Arguments, Options, Program};
use sake_testkit::{CLASSEXW, CLASSEXW_EXIT, CLASSEXW_GOLDEN};
use sake_wasm::{TargetProfile, dispatch::Limits};

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

/// # 契約
/// - 前: arguments は classexw の一文字の手順か、引数なし
/// - 後: 参照実行器と強制した二つの Wasm 段で終了・入出力・ホストから見える結果を照合する
#[cfg(test)]
fn check(arguments: &str, expected: End, stdout: &[u8]) {
    let program = Program::exe(CLASSEXW).with_arguments(Arguments::new(arguments).unwrap());
    let behavior = Behavior::default();
    let options = Options::default();
    let (outcome, seen, _) = translate::same(program, behavior, options, Limits::DEFAULT);
    assert_eq!(outcome.end, expected, "{arguments:?}");
    assert_eq!(seen.stdout, stdout, "{arguments:?}");
    assert!(seen.stderr.is_empty() && seen.open.is_empty() && seen.outputs.is_empty());
    let mut forced = translate::jit(TargetProfile::OPTIMIZED_AT_ONCE, Limits::DEFAULT);
    assert_eq!(translate::execute(program, behavior, options, &mut forced), (outcome, seen), "{arguments:?}");
    let stats = forced.stats();
    assert!(stats.compiled > 0 && stats.optimized_steps > 0, "{stats:?}");
}

#[test]
fn measured_registration_rows_match_windows() {
    let mut rows = CLASSEXW_GOLDEN.split_inclusive(|&byte| byte == b'\n');
    for (arguments, count) in [("w", 3), ("s", 1), ("a", 3)] {
        let stdout = rows.by_ref().take(count).flatten().copied().collect::<Vec<_>>();
        assert_eq!(stdout.iter().filter(|&&byte| byte == b'\n').count(), count);
        check(arguments, End::Exited { code: CLASSEXW_EXIT, exception: None }, &stdout);
    }
    assert_eq!(rows.next(), None);
    check("", End::Exited { code: CLASSEXW_EXIT, exception: None }, CLASSEXW_GOLDEN);
}

#[test]
fn unsupported_crossings_stop_by_name_and_atom() {
    for (api, modes) in [("GetClassInfoA", ["q", "Q"]), ("CreateWindowExA", ["c", "C"]), ("UnregisterClassA", ["u", "U"])] {
        for mode in modes {
            check(mode, End::Unsupported(Unsupported::Api { api, case: Case::User32(User32Case::WideClass) }), &[]);
        }
    }
}

#[test]
fn short_does_not_register_and_unmeasured_inputs_stop() {
    check("m", End::Exited { code: CLASSEXW_EXIT, exception: None }, &[]);
    for (mode, case) in [
        ("b", User32Case::EmptyNameOrSystemClass),
        ("e", User32Case::EmptyNameOrSystemClass),
        ("l", User32Case::ClassNameOver256Words),
        ("x", User32Case::NonAsciiClassName),
        ("n", User32Case::OtherWideClassForm),
        ("t", User32Case::OtherWideClassForm),
        ("i", User32Case::OtherWideClassForm),
    ] {
        check(mode, End::Unsupported(Unsupported::Api { api: "RegisterClassExW", case: Case::User32(case) }), &[]);
    }
}

#[test]
fn wide_query_checks_descriptor_bounds_and_class_scope() {
    check("p", End::Exited { code: CLASSEXW_EXIT, exception: None }, &[]);
    for (mode, case) in [
        ("z", User32Case::OtherClassQuery),
        ("v", User32Case::OtherClassQuery),
        ("j", User32Case::OtherClassForm),
        ("f", User32Case::OtherClassForm),
        ("k", User32Case::UnreadableOrWrongCbSize),
    ] {
        check(mode, End::Unsupported(Unsupported::Api { api: "GetClassInfoExW", case: Case::User32(case) }), &[]);
    }
}
