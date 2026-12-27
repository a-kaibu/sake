//! Windows のプログラムの実行の入口: 本体 ([`sake`]) に、葉の DLL の crate を組み合わせる。
//!
//! 本体の実行統括は、入れる葉の DLL ([`sake::win::leaf::Leaves`]) を型で受け取る。ここはそれを [`All`] に決めるだけで、振る舞いは持たない。
//! 葉の DLL を直したときに作り直すのは、その crate とここだけになる。

#[cfg(flux)]
extern crate flux_core;

pub mod leaves;
pub mod trace;

use sake::host::Host;
use sake::run::{Courier, Drives, Executor, Options, Outcome, Program, Reference};

use sake_save::shape::{Ledger, Shapes};

pub use leaves::{All, SHELF};

/// 全ての葉の DLL を入れた、動いている一つの実行 ([`sake::session::Session`])。
pub type Session<H, X> = sake::session::Session<H, X, All>;

/// 実行の保存 ([`sake::session::Session::save`]) の形の台帳。葉の DLL の続きは、土台がバイト列として持つので、別の入口にする。
#[must_use]
pub fn ledger() -> Ledger {
    let shapes = Shapes::default();
    let mut roots = sake_ordered::BTreeMap::from([("save".to_owned(), sake::run::saved_shape::<All>(&shapes))]);
    roots.extend(leaves::continuations(&shapes).into_iter().map(|(dll, shape)| (format!("next.{}", dll.name()), shape)));
    Ledger::new(roots, shapes)
}

/// 実行ファイル `exe` を `host` の上で、終わるまで実行する。
///
/// # 契約
/// - 後: 参照の実行器で、終わるまで実行した結果 (終わり方・命令の数・時刻・ゲストの最大の量) @test(sake::headless the_default_host_matches_windows)
/// - 変える: host
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H>(&mut H, &[u8], Options) -> Outcome)]
pub fn run<H: Host>(host: &mut H, exe: &[u8], options: Options) -> Outcome {
    run_with(host, &mut Reference, exe, options)
}

/// [`run`] と同じく実行し、命令は `executor` で実行する。
///
/// # 契約
/// - 後: `executor` で、終わるまで実行した結果 @test(sake::headless the_default_host_matches_windows)
/// - 変える: executor, host
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H, X>(&mut H, &mut X, &[u8], Options) -> Outcome)]
pub fn run_with<H: Host, X: Executor>(host: &mut H, executor: &mut X, exe: &[u8], options: Options) -> Outcome {
    run_program(host, executor, Program::exe(exe), options)
}

/// [`run`] と同じく実行し、import は同じ所の DLL (`program.libraries`) からも探す ([`sake::run::run_program`])。
pub fn run_program<H: Host, X: Executor>(host: &mut H, executor: &mut X, program: Program<'_>, options: Options) -> Outcome {
    sake::run::run_program(All::default(), host, executor, program, options)
}

/// [`run_program`] と同じく実行し、区切りごとに `courier` が外との通信を運ぶ ([`sake::run::run_carried`])。`source` は
/// この機械が外へ出るときの番地。
pub fn run_networked<H: Host, X: Executor, C: Courier<All>>(host: &mut H, executor: &mut X, program: Program<'_>, options: Options, (source, courier): ([u8; 4], &mut C)) -> Outcome {
    let mut leaves = All::default();
    leaves.network().wire().open_network(source);
    sake::run::run_carried(leaves, host, executor, program, options, courier)
}

/// 全ての葉の DLL を入れた実行 ([`Drives`])。
pub trait Run: Drives {
    /// `program` をこのホストの上で、参照実行器で終わるまで実行する ([`run_program`] と同じ)。
    fn run<'p>(&mut self, program: impl Into<Program<'p>>, options: Options) -> Outcome {
        self.drive(&mut All::default(), program.into(), options)
    }
}

impl<H: Drives> Run for H {}
