//! i386 の通常の W クラス。実機との比較は登録と同じ文字種の照会。操作の拒否は別に確かめる。

use sake::end::{End, Unsupported};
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
            check(mode, End::Unsupported(Unsupported::Api { api, case: "W で登録したクラス" }), &[]);
        }
    }
}

#[test]
fn short_does_not_register_and_unmeasured_inputs_stop() {
    check("m", End::Exited { code: CLASSEXW_EXIT, exception: None }, &[]);
    for (mode, case) in [
        ("b", "空の名前またはシステムのクラス"),
        ("e", "空の名前またはシステムのクラス"),
        ("l", "終端込みで 256 語を超えるクラスの名前"),
        ("x", "ASCII でないクラスの名前"),
        ("n", "実行ファイルの通常の WNDCLASSEXW 以外"),
        ("t", "実行ファイルの通常の WNDCLASSEXW 以外"),
        ("i", "実行ファイルの通常の WNDCLASSEXW 以外"),
    ] {
        check(mode, End::Unsupported(Unsupported::Api { api: "RegisterClassExW", case }), &[]);
    }
}

#[test]
fn wide_query_checks_descriptor_bounds_and_class_scope() {
    check("p", End::Exited { code: CLASSEXW_EXIT, exception: None }, &[]);
    for (mode, case) in [
        ("z", "実行ファイルの明示か文字列のクラス名でない照会"),
        ("v", "実行ファイルの明示か文字列のクラス名でない照会"),
        ("j", "登録済みの通常の W クラスでない照会"),
        ("f", "登録済みの通常の W クラスでない照会"),
        ("k", "読めない cbSize または 48 でない cbSize"),
    ] {
        check(mode, End::Unsupported(Unsupported::Api { api: "GetClassInfoExW", case }), &[]);
    }
}
