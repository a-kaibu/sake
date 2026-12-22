//! 翻訳した実行: 同じ実行ファイルを、参照実行器と、翻訳したブロックを Wasm で動かす統括
//! (sake-wasm の Translator と sake-wasmi の実行器) で動かし、終わり方・命令の数・仮想時刻・
//! ホストから見えた全て (標準出力・標準エラー・画面・音・ファイルの内容・開いたファイル・要求の数。
//! [`sake_host_fake::Seen`]) が全て等しいことを確かめる。翻訳した実行は Windows 実機の出力
//! (`guest/headless.golden`) とも一致する。

#[cfg(test)]
#[path = "common/dlls.rs"]
mod dlls;

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;

#[cfg(test)]
#[path = "common/signatures.rs"]
mod signatures;

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[cfg(test)]
mod translated {
    use super::translate::{execute, jit, same};
    use kome::{Budget, Duration, Limits};
    use proptest::prelude::*;
    use super::behaviors::behaviors;
    use sake::end::End;
    use sake::host::Output;
    use sake_host_fake::{Behavior, Seen};
    use sake::run::{CodePage, Options, Outcome, Program, Reference};
    use sake_testkit::synth::{from_bytes, program, program_after};
    use sake_testkit::{EXIT_DURING_READ, HEADLESS, HEADLESS_EXIT, HEADLESS_GOLDEN, WINDOW, WINDOW_EXIT, WINDOW_GOLDEN, GDI, GDI_EXIT, GDI_GOLDEN, INPUT, INPUT_EXIT, INPUT_GOLDEN, GUI, GUI_EXIT, GUI_GOLDEN, TLS, TLS_EXIT, TLS_GOLDEN, CRITSEC, CRITSEC_EXIT, CRITSEC_GOLDEN, DLL, DLL_EXIT, DLL_GOLDEN};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Coverage, Limits as CacheLimits, Stage};

    /// 意味の差分の試験: 参照実行器と、初めから baseline で翻訳する実行と、初めから最適化の段で翻訳する実行を
    /// 比べ、二つの翻訳した実行の、どの命令をどの段が実行したかの記録を返す (通常の閾値で段を上げる振る舞いは
    /// [`same`] が別に確かめる)。
    fn forced<'p>(program: impl Into<Program<'p>>, behavior: Behavior, options: Options) -> (Outcome, Seen, [Coverage; 2]) {
        let program = program.into();
        let expected = execute(program, behavior, options, &mut Reference);
        let mut coverages = [Coverage::default(), Coverage::default()];
        for (profile, coverage) in [TargetProfile::BASELINE, TargetProfile::OPTIMIZED_AT_ONCE].into_iter().zip(&mut coverages) {
            let mut translator = sake_jit::Jit(jit(profile, CacheLimits::DEFAULT).0.with_coverage());
            assert_eq!(execute(program, behavior, options, &mut translator), expected, "{profile:?}");
            *coverage = translator.coverage().cloned().unwrap_or_default();
        }
        (expected.0, expected.1, coverages)
    }

    /// 入口に置いた命令の列 (番地, 機械語, 初めから最適化の段で翻訳する実行でその命令を実行する段)。最後の
    /// EAX (48) を終了コードにする。最適化の段が持ち上げない命令 (bt) は、その命令だけの baseline のブロックに
    /// なる ([`sake_wasm::Tiering::Direct`])。持ち上げる命令を増やしたら、ここの段を書き換える (段が変わったことを、
    /// この試験が知らせる)。
    const FORCED: [(u32, &[u8], Stage); 10] = [
        (0x0040_1000, &[0xB8, 7, 0, 0, 0], Stage::Optimized), // mov eax, 7
        (0x0040_1005, &[0xBB, 3, 0, 0, 0], Stage::Optimized), // mov ebx, 3
        (0x0040_100A, &[0xF7, 0xE3], Stage::Optimized),       // mul ebx (21)
        (0x0040_100C, &[0x0F, 0xA3, 0xD8], Stage::Baseline),  // bt eax, ebx (CF だけ)
        (0x0040_100F, &[0x01, 0xD8], Stage::Optimized),       // add eax, ebx (24)
        (0x0040_1011, &[0x0F, 0xAF, 0xC3], Stage::Optimized), // imul eax, ebx (72)
        (0x0040_1014, &[0xD1, 0xE0], Stage::Optimized),       // shl eax, 1 (144)
        (0x0040_1016, &[0x0F, 0xBC, 0xC8], Stage::Optimized), // bsf ecx, eax (4)
        (0x0040_1019, &[0x31, 0xD2], Stage::Optimized),       // xor edx, edx
        (0x0040_101B, &[0xF7, 0xF3], Stage::Optimized),       // div ebx (48)
    ];

    /// 狙った命令を、狙った段で実行した: 初めから baseline で翻訳する実行では baseline のブロックが、初めから
    /// 最適化の段で翻訳する実行では表の段のブロックが、各命令を実行し、参照実行器へ落ちていない (結果が参照
    /// 実行器と同じでも、狙った段を通っていなければ、その段の意味を確かめたことにならない。レビュー ada52fb7 §4)。
    #[test]
    fn every_instruction_runs_in_the_stage_it_is_forced_to() {
        let code: Vec<u8> = FORCED.iter().flat_map(|(_, bytes, _)| bytes.iter().copied()).collect();
        let exe = program_after(&code, &[], &[]);
        let (outcome, _, [baseline, optimized]) = forced(exe.as_slice(), Behavior::default(), Options::default());
        assert_eq!(outcome.end, End::Exited { code: 48, exception: None });
        for (pc, _, stage) in FORCED {
            assert_eq!(baseline.stages(pc), [Stage::Baseline].into(), "{pc:#x} (baseline)");
            assert_eq!(optimized.stages(pc), [stage].into(), "{pc:#x} (最適化の段)");
        }
        // 記録を取らない統括は記録を持たない。
        assert_eq!(jit(TargetProfile::BASELINE, CacheLimits::DEFAULT).coverage(), None);
    }

    #[test]
    fn the_headless_scenario_translated_matches_windows() {
        let (outcome, seen, translator) = same(HEADLESS, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
        // 書いたファイルの内容も比べた (参照実行器と同じで、空でない)。
        let written = sake::host::HostPath::new(vec![sake::text::Wtf8::from("written.txt")]).folded().into_path();
        assert_eq!(seen.files.get(&written).map(Vec::as_slice), Some(&b"sake-wrote-this-file"[..]));
        assert!(seen.open.is_empty() && seen.stderr.is_empty(), "{seen:?}");
        // 命令の大半を翻訳したコードが実行した (参照実行器へ落ちてばかりではない)。
        let stats = translator.stats();
        assert!(stats.compiled > stats.interpreted, "{stats:?}");
        // 翻訳したコードが実行した命令の大半は、最適化の段のブロックが実行した。
        assert!(stats.optimized_steps.saturating_mul(2) > stats.compiled, "{stats:?}");
    }

    /// 翻訳したブロックの中からゲストの手続きを呼び、戻ってきた後も翻訳した実行を続ける。
    #[test]
    fn the_window_scenario_translated_matches_windows() {
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(WINDOW, Behavior::default(), Options::default(), limits);
            assert_eq!(outcome.end, End::Exited { code: WINDOW_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(WINDOW_GOLDEN));
        }
    }

    /// 翻訳した実行でも、DIB のメモリへの GDI の描画とゲストの直の読み書きが Windows 実機と同じ。
    #[test]
    fn the_gdi_scenario_translated_matches_windows() {
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(GDI, Behavior::default(), Options::default(), limits);
            assert_eq!(outcome.end, End::Exited { code: GDI_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(GDI_GOLDEN));
        }
    }

    /// 翻訳した実行でも、入力のメッセージの列・活性化・フォーカス・キーの状態が Windows 実機と同じ。
    #[test]
    fn the_input_scenario_translated_matches_windows() {
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(INPUT, Behavior::default(), Options { code_page: CodePage::Western, ..Options::default() }, limits);
            assert_eq!(outcome.end, End::Exited { code: INPUT_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(INPUT_GOLDEN));
        }
    }

    /// 翻訳した実行でも、GUI のシナリオ (描画・入力・音) が Windows 実機と同じ。
    #[test]
    fn the_gui_scenario_translated_matches_windows() {
        let options = Options { code_page: CodePage::Western, ..Options::default() };
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(GUI, Behavior::default(), options, limits);
            assert_eq!(outcome.end, End::Exited { code: GUI_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(GUI_GOLDEN));
            assert!(seen.outputs.iter().any(|output| matches!(output, Output::Frame(_))) && seen.outputs.iter().any(|output| matches!(output, Output::Sound(_))), "画面と音を比べていない");
        }
    }

    /// 翻訳した実行でも、音声のシナリオが Windows 実機と同じ。
    #[test]
    fn the_audio_scenario_translated_matches_windows() {
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(sake_testkit::AUDIO, Behavior::default(), Options::default(), limits);
            assert_eq!(outcome.end, End::Exited { code: sake_testkit::AUDIO_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::AUDIO_GOLDEN));
            assert!(seen.outputs.iter().any(|output| matches!(output, Output::Sound(_))), "音を比べていない");
        }
    }

    /// BltFast の矩形・キー・クリッパの優先順を、参照実行器と両翻訳段で通す。
    #[test]
    fn the_ddclip_scenario_translated_matches_windows() {
        let (outcome, seen, _) = forced(sake_testkit::DDCLIP, Behavior::default(), Options::default());
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::DDCLIP_EXIT, exception: None });
        assert_eq!(seen.stdout, sake_testkit::DDCLIP_GOLDEN);
        assert!(seen.stderr.is_empty());
    }

    /// BltFast の未設定・両指定・上位バイトの検査を、参照実行器と両翻訳段で通す。
    #[test]
    fn the_ddkey_scenario_translated_matches_windows() {
        let (outcome, seen, _) = forced(sake_testkit::DDKEY, Behavior::default(), Options::default());
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::DDKEY_EXIT, exception: None });
        assert_eq!(seen.stdout, sake_testkit::DDKEY_GOLDEN);
        assert!(seen.stderr.is_empty());
    }

    /// 翻訳した実行でも、DirectDraw のシナリオが Windows 実機と同じ。
    #[test]
    fn the_ddraw_scenario_translated_matches_windows() {
        for limits in [CacheLimits::DEFAULT, CacheLimits { blocks: 8, bytes: 1 << 16 }] {
            let (outcome, seen, _) = same(sake_testkit::DDRAW, Behavior::default(), Options::default(), limits);
            assert_eq!(outcome.end, End::Exited { code: sake_testkit::DDRAW_EXIT, exception: None });
            assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::DDRAW_GOLDEN));
            assert!(seen.outputs.iter().any(|output| matches!(output, Output::Frame(_))), "画面を比べていない");
        }
    }

    /// 翻訳した実行でも、計算のシナリオ (呼び出し・分岐・表を引くアクセスが多い) が Windows 実機と同じ。
    #[test]
    fn the_compute_scenario_translated_matches_windows() {
        let (outcome, seen, translator) = same(sake_testkit::COMPUTE, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::COMPUTE_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::COMPUTE_GOLDEN));
        // ブロックからブロックへ直に移るので、ホストからの呼び出しは命令の数よりずっと少ない
        // (つながなければ 34 万回、つないで 1289 回)。
        let stats = translator.stats();
        assert!(stats.calls.saturating_mul(1000) < stats.compiled, "{stats:?}");
    }

    /// x87 の命令は翻訳せずに参照実行器で動かす。その前後を翻訳した実行も、Windows 実機と同じ。
    #[test]
    fn the_x87_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::X87, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::X87_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::X87_GOLDEN));
    }

    /// SSE の命令は翻訳せずに参照実行器で動かす。#XM・#GP の例外と、ハンドラが CONTEXT の MXCSR と XMM を
    /// 書き換えて続けた後も、翻訳した実行は Windows 実機と同じ。
    #[test]
    fn the_sse_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::SSE, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::SSE_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::SSE_GOLDEN));
    }

    /// ゲストの C のランタイム (sake の msvcrt.dll) の確保と文字列の関数も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_crt_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::CRT, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::CRT_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::CRT_GOLDEN));
    }

    /// スレッドごとの記憶域の番号 (TlsAlloc など) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_slots_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::SLOTS, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::SLOTS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::SLOTS_GOLDEN));
    }

    /// プロセスの名前とコマンド行も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_process_scenario_translated_matches_windows() {
        let name = sake::run::ExeName::new("process.exe").expect("名前");
        let program = Program::exe(sake_testkit::PROCESS).named(name);
        let (outcome, seen, _) = same(program, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::PROCESS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::PROCESS_GOLDEN));
    }

    /// 環境変数も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_environ_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::ENVIRON, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::ENVIRON_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::ENVIRON_GOLDEN));
    }

    /// ファイルの位置と長さも、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_seek_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::SEEK, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::SEEK_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::SEEK_GOLDEN));
    }

    /// C のランタイムの流れ (sake の msvcrt.dll) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_stdio_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::STDIO, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::STDIO_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::STDIO_GOLDEN));
    }

    /// C のランタイムの書式つきの書き出し (sake の msvcrt.dll) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_printf_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::PRINTF, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::PRINTF_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::PRINTF_GOLDEN));
    }

    /// スレッドを終えることも、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_threadexit_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::THREADEXIT, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::THREADEXIT_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::THREADEXIT_GOLDEN));
    }

    /// 非局所の飛び越し (sake の msvcrt.dll) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_jump_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::JUMP, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::JUMP_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::JUMP_GOLDEN));
    }

    /// "C" のロケールとエラーの文
    #[test]
    fn the_locale_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::LOCALE, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::LOCALE_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::LOCALE_GOLDEN));
    }

    /// msvcrt の中の錠
    #[test]
    fn the_locks_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::LOCKS, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::LOCKS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::LOCKS_GOLDEN));
    }

    /// 文字から浮動小数点数
    #[test]
    fn the_atof_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::ATOF, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::ATOF_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::ATOF_GOLDEN));
    }

    /// 合図 (signal・raise) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_signal_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::SIGNAL, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::SIGNAL_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::SIGNAL_GOLDEN));
    }

    /// 異常な終わり (abort) も、翻訳した実行で Windows 実機と同じ (標準エラーと終了コード 3)。
    #[test]
    fn the_abort_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::ABORT, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::ABORT_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::ABORT_GOLDEN));
        assert_eq!(String::from_utf8_lossy(&seen.stderr), String::from_utf8_lossy(sake_testkit::ABORT_STDERR));
    }

    /// 実行時のエラーで終わること (_amsg_exit) も、翻訳した実行で Windows 実機と同じ (標準エラーと終了コード 255)。
    #[test]
    fn the_amsgexit_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::AMSGEXIT, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::AMSGEXIT_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::AMSGEXIT_GOLDEN));
        assert_eq!(String::from_utf8_lossy(&seen.stderr), String::from_utf8_lossy(sake_testkit::AMSGEXIT_STDERR));
    }

    /// モジュールと起動の情報 (GetModuleHandleA/W・SetUnhandledExceptionFilter・GetStartupInfoA) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_modules_scenario_translated_matches_windows() {
        let name = sake::run::ExeName::new("modules.exe").expect("名前");
        let (outcome, seen, _) = same(Program::exe(sake_testkit::MODULES).named(name), Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::MODULES_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::MODULES_GOLDEN));
        assert!(seen.stderr.is_empty(), "{:?}", String::from_utf8_lossy(&seen.stderr));
    }

    /// C のランタイムの起動と終わり (sake の msvcrt.dll) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_crtstart_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::CRTSTART, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::CRTSTART_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::CRTSTART_GOLDEN));
    }

    /// TLS の変数と関数 (入口の前・新しいスレッド・終わるとき) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_tls_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(TLS, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: TLS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(TLS_GOLDEN));
    }

    /// クリティカルセクションの待ちと排他も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_critical_section_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(CRITSEC, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: CRITSEC_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(CRITSEC_GOLDEN));
    }

    /// 実行ファイルと同じ所の DLL (再配置した DLL を含む) のコードも、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_dll_scenario_translated_matches_windows() {
        let libraries = super::dlls::both();
        let program = Program::exe(DLL).with_libraries(&libraries);
        let (outcome, seen, _) = same(program, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: DLL_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(DLL_GOLDEN));
    }

    #[test]
    fn a_small_code_cache_gives_the_same_run() {
        for limits in [CacheLimits { blocks: 8, bytes: 1 << 16 }, CacheLimits { blocks: 0, bytes: 0 }] {
            same(HEADLESS, Behavior::default(), Options::default(), limits);
        }
    }

    #[test]
    fn exiting_during_a_read_translated_gives_the_same_run() {
        let behavior = Behavior { latency: Duration::from_nanos(5_000_000), ..Behavior::default() };
        same(EXIT_DURING_READ, behavior, Options::default(), CacheLimits::DEFAULT);
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 6, ..ProptestConfig::default() })]

        /// どんなホストの振る舞いと実行の区切り (quantum) でも、翻訳した実行は参照実行器と等しい。
        #[test]
        fn any_host_and_quantum_give_the_same_run(behavior in behaviors(), quantum in 1u64..5_000) {
            let options = Options { limits: Limits::DEFAULT.with_quantum(Budget::new(quantum)), ..Options::default() };
            same(HEADLESS, behavior, options, CacheLimits::DEFAULT);
        }

        /// 互換層の関数を任意の引数で呼ぶ実行ファイルでも、翻訳した実行は参照実行器と等しい。
        #[test]
        fn any_calls_give_the_same_run(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
            let (calls, data) = from_bytes(&bytes, &super::signatures::kernel32());
            let options = Options { step_limit: 200_000, ..Options::default() };
            same(&program(&calls, &data), Behavior::default(), options, CacheLimits::DEFAULT);
        }
    }
}
