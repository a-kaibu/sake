//! 試験の中で組んだ 16 ビットのプログラムを走らせる。プログラムは違いを見つけた確かめの番号で終わり、全て合えば 0 で終わる。

use sake::end::End;
use sake::run::Options;
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::ne::{Program, Word};
use sake_windows::Run;

/// `program` を走らせた終わり方と、画面を受けたホスト。組めないプログラムは空のファイルにして、読めない実行ファイルとして終わる。
pub fn hosted(program: Program) -> (End, FakeHost) {
    let mut host = FakeHost::new(Behavior::default());
    let end = host.run(&program.build().unwrap_or_default(), Options::default()).end;
    (end, host)
}

/// 全ての確かめが合って終わる。
pub fn passes(mut program: Program) -> FakeHost {
    program.exit(0);
    let (end, host) = hosted(program);
    assert_eq!(end, End::Exited { code: 0, exception: None });
    host
}

/// 関数を呼び、AX の値を位置 `at` に残す。
pub fn kept(program: &mut Program, module: &'static str, name: &'static str, at: u16) {
    program.call(module, name);
    program.store(Word::Ax, at);
}
