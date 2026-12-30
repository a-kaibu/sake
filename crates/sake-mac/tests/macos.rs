//! 本物の macOS 26 の、実行ファイルの始め方と終わり方との照合。
//!
//! 実行ファイル 488 個 (sake-macho の tests/macos) は、読み込みから終わりまでをこの crate で動かし、出力と終わり方を比べる。

#[cfg(test)]
mod common;

#[cfg(test)]
#[path = "start/synthetic.rs"]
mod synthetic;

#[cfg(test)]
mod macos {
    use sake_core::exec::{Reference, WideExecutor};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_jit::WideJit;
    use sake_mac::input::Whole;
    use sake_mac::end::End;
    use sake_mac::run::{self, Options, Outcome};
    use sake_mac::stack::Contents;
    use sake_macho::Refusal;
    use sake_ssa::x64::X64;
    use sake_wasm::dispatch::Limits as Blocks;
    use sake_wasm::wide::dispatch::{Profile, WideTranslator};
    use sake_wasmi::wide::Wasmi;
    use sake_x64::Cpu;
    use sake_x64::exec::Exit;

    use crate::common::{files, hex};

    pub(crate) const CONTENTS: Contents<'static> = Contents { path: b"/private/tmp/a", arguments: &[b"/private/tmp/a"], environment: &[] };

    type Jit = WideJit<X64, Wasmi<X64>>;

    /// 翻訳したコードで動かす実行器。`cold` 回までは参照実行器で動かしてから翻訳する。
    pub(crate) fn translated(cold: u32) -> Jit {
        WideJit(WideTranslator::new(Wasmi::new().unwrap(), Profile { translate_after: cold, ..Profile::OPTIMIZING }, Blocks::DEFAULT))
    }

    /// `executor` で `steps` 個までの命令を実行した終わり方と出力。
    pub(crate) fn execute_with<X: WideExecutor<Cpu, Exit = Exit>>(executor: &mut X, file: &[u8], steps: u64) -> (Outcome, Vec<u8>) {
        let mut host = FakeHost::new(Behavior::default());
        let options = Options { step_limit: steps, ..Options::default() };
        let outcome = run::run(&mut host, &mut Whole(&[]), executor, &mut files(), file, CONTENTS, options);
        (outcome, host.stdout().to_vec())
    }

    pub(crate) fn execute(file: &[u8]) -> (End, Vec<u8>) {
        let (outcome, out) = execute_with(&mut Reference, file, 100_000);
        (outcome.end, out)
    }

    /// 記録された全ての実行ファイルが、翻訳したコードでも参照実行器と同じ命令の数で同じ終わり方をし、同じ出力を出す。一つの
    /// 実行器を使い回すので、前の実行のコードが残れば違う終わり方になる。
    #[test]
    fn translated_programs_end_as_the_reference() {
        let mut jit = translated(0);
        for (name, file, _) in sake_testkit::mac::files().unwrap() {
            assert_eq!(execute_with(&mut jit, &file, 100_000), execute_with(&mut Reference, &file, 100_000), "{name}");
        }
        assert!(jit.0.stats().translated > 400, "{:?}", jit.0.stats());
    }

    /// 32 KiB のスタックへ頁をまたぐ番地で書き、読んで整数と倍精度で足し合わせるループを二度回す。一度めは誤差の無い計算だけで、
    /// その終わりの割り算が初めて不正確の印を立てる。どちらもほぼ全ての命令が翻訳したコードの中で動き、途中のどこで実行量を使い切っても、
    /// 結果は参照実行器と同じ。
    #[test]
    fn a_loop_of_exact_floats_stays_translated_until_the_first_rounding() {
        let file = sake_testkit::mac::float_loop().unwrap();
        for limit in [1, 1000, 77_777, 1_000_000] {
            let mut jit = translated(2);
            let (outcome, out) = execute_with(&mut jit, &file, limit);
            assert_eq!((outcome, out.clone()), execute_with(&mut Reference, &file, limit), "{limit}");
            if limit == 1_000_000 {
                assert_eq!((outcome.end, out.len()), (End::Exited(0), 32));
                let stats = jit.0.stats();
                assert!(stats.interpreted < outcome.steps / 100, "{stats:?}");
            }
        }
    }

    #[test]
    fn every_file_ends_as_on_macos() {
        let (mut wrong, mut outside) = (Vec::new(), Vec::new());
        let files = sake_testkit::mac::files().unwrap();
        assert_eq!(files.len(), 488);
        for (name, file, expected) in files {
            let (end, out) = execute(&file);
            let end = match end {
                End::Exited(code) => format!("exit {code}"),
                End::Signaled(signal) => format!("signal {}", signal.number()),
                End::Refused(Refusal::NotExecutable) => "errno 8".to_owned(),
                End::Refused(Refusal::OtherProcessor) => "errno 86".to_owned(),
                End::Refused(Refusal::BadTable) => "errno 88".to_owned(),
                // 動的リンカから始まる三つと、IRETQ (0xCF) から始まる一つは、対応範囲の外だと答えて止まる。
                End::Unsupported(_) => {
                    outside.push((name, format!("{end:?}")));
                    continue;
                }
                End::Refused(Refusal::Killed(_)) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => format!("{end:x?}"),
            };
            let answer = format!("{end} {}", hex(&out));
            if answer.trim_end() != expected {
                wrong.push(format!("{name}: {answer} (macOS は {expected})"));
            }
        }
        let ends: Vec<_> = outside.iter().map(|(name, end)| (*name, end.split_once(" {").map_or(end.as_str(), |(kind, _)| kind))).collect();
        assert_eq!(ends, [
            ("start-at-header", "Unsupported(Instruction(Unsupported"),
            ("with-linker", "Unsupported(Linker)"),
            ("with-linker-flags-4", "Unsupported(Linker)"),
            ("with-linker-flags-85", "Unsupported(Linker)"),
        ]);
        assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }
}
