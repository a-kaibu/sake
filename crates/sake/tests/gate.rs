//! 互換層の関数を任意の引数で呼ぶ: 作った実行ファイル ([`sake_testkit::synth`]) で、表の
//! 全ての関数を、即値・データの中の位置・疑似ハンドルなどの引数で順に呼ぶ。どの呼び出しの
//! 列でも、ランタイム内部の障害 ([`End::Broken`]) にならず、資源を残さずに終わることを
//! 確かめる (残れば `Broken::Leak` になる)。fuzz/ の `gate` は同じ入力の読み方で長く探す。

use proptest::prelude::*;
use sake::end::End;
use sake::host::fake::{Behavior, FakeHost};
use sake::run::{Options, Outcome, run};
use sake::win::api::APIS;
use sake_testkit::synth::{Arg, Call, Signature, from_bytes, program};
use sake_testkit::HEADLESS_DATA;

fn signatures() -> Vec<Signature> {
    APIS.iter().map(|api| (api.name, api.args)).collect()
}

fn execute(exe: &[u8]) -> Outcome {
    let mut host = FakeHost::new(Behavior::default());
    host.add_file("data.txt", HEADLESS_DATA);
    run(&mut host, exe, Options { step_limit: 200_000, ..Options::default() })
}

fn call(function: &'static str, args: &[Arg]) -> Call {
    Call { function, args: args.to_vec() }
}

#[test]
fn a_built_program_calls_functions_in_order() {
    let exe = program(&[call("SetLastError", &[Arg::Value(7)]), call("GetLastError", &[])], &[]);
    assert_eq!(execute(&exe).end, End::Exited { code: 7, exception: None });
}

#[test]
fn a_built_program_passes_addresses_in_its_data() {
    // CreateFileA("data.txt", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL) の後、
    // CloseHandle は開いたハンドルを知らないので、終了コードは CreateFileA の結果ではなく
    // 最後の呼び出し (GetLastError) の結果になる。ファイルが在るので 0。
    let calls = [
        call("SetLastError", &[Arg::Value(5)]),
        call("CreateFileA", &[Arg::Data(0), Arg::Value(0x8000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]),
        call("GetLastError", &[]),
    ];
    let outcome = execute(&program(&calls, b"C:\\data.txt\0"));
    assert_eq!(outcome.end, End::Exited { code: 0, exception: None });
    let missing = execute(&program(&calls, b"C:\\none.txt\0"));
    assert_eq!(missing.end, End::Exited { code: 2, exception: None });
}

#[test]
fn every_function_with_zero_arguments_keeps_the_runtime_whole() {
    for api in &APIS {
        let args = vec![Arg::Value(0); usize::from(api.args)];
        let outcome = execute(&program(&[Call { function: api.name, args }], &[]));
        assert!(!matches!(outcome.end, End::Broken(_)), "{}: {:?}", api.name, outcome.end);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 任意の呼び出しの列でも、ランタイムは壊れず、資源を残さない。
    #[test]
    fn any_calls_keep_the_runtime_whole(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let (calls, data) = from_bytes(&bytes, &signatures());
        let outcome = execute(&program(&calls, &data));
        prop_assert!(!matches!(outcome.end, End::Broken(_)), "{calls:?}: {:?}", outcome.end);
        prop_assert!(!matches!(outcome.end, End::BadImage(_)), "{calls:?}: {:?}", outcome.end);
    }
}
