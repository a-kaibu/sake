//! Node (V8) のホストの縦断試験: sake_node.wasm を node/run.mjs で動かし、試験のゲストを
//! 翻訳したブロック (V8) と参照実行器の両方で実行する。出力・終了コード・命令の数が互いに
//! 等しく、縦断シナリオは Windows 実機の出力 (`guest/headless.golden`) と同じであることを
//! 確かめる。
//!
//! sake_node.wasm は試験が今のソースから作り直す (`cargo build -p sake-node --target wasm32-unknown-unknown --release`。
//! `sake-ci test` が先に作っていれば何もしない)。変異試験 (cargo-mutants) は変えたソースの写しで試験を走らせるので、
//! 試験が作らないと変異を入れる前の wasm を動かしてしまい、sake-node の変異を捕まえられない。

#[cfg(test)]
mod common;

#[cfg(test)]
mod node {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::common::{Ran, WESTERN, number, repository, run_args, url, wasm};
    use kome::Instant;
    use sake::end::End;
    use sake::host::Clock;
    use sake_drive::scenes::Scenes;
    use sake::run::{CodePage, Options, Outcome, Reference, Screen, Slice, Wait};
    use sake::session::{Advanced, Flow, Started};
    use sake_windows::{Session, run_program};
    use sake_host_native::NativeHost;
    use sake_meter::event::Mark;
    use sake_meter::profile::Profile;
    use sake_testkit::{EXIT_DURING_READ, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN, WINDOW, WINDOW_EXIT, WINDOW_GOLDEN, GDI, GDI_EXIT, GDI_GOLDEN, INPUT, INPUT_EXIT, INPUT_GOLDEN, GUI, GUI_EXIT, GUI_GOLDEN};

    /// 試験のゲストとデータを置いたディレクトリ。
    fn guests(name: &str) -> PathBuf {
        let dir = repository().join("target/node-test").join(name);
        // 前の実行がゲストに残させたファイルは、記憶域の答えを変えるので消す。
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        for (file, bytes) in [("headless.exe", HEADLESS), ("exit_during_read.exe", EXIT_DURING_READ), ("window.exe", WINDOW), ("gdi.exe", GDI), ("input.exe", INPUT), ("gui.exe", GUI), ("audio.exe", sake_testkit::AUDIO), ("ddraw.exe", sake_testkit::DDRAW), ("compute.exe", sake_testkit::COMPUTE), ("clock.exe", sake_testkit::CLOCK), ("benchclick.exe", sake_testkit::BENCHCLICK), ("folders.exe", sake_testkit::FOLDERS), ("movecopy.exe", sake_testkit::MOVECOPY), ("findfile.exe", sake_testkit::FINDFILE), ("hardlink.exe", sake_testkit::HARDLINK), ("setend.exe", sake_testkit::SETEND), ("data.txt", HEADLESS_DATA)] {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
        dir
    }

    fn run(dir: &Path, exe: &str, reference: bool) -> Ran {
        run_args(dir, exe, reference, &[])
    }

    #[test]
    fn the_node_host_matches_windows_with_v8_compiled_blocks() {
        let dir = guests("headless");
        let translated = run(&dir, "headless.exe", false);
        let reference = run(&dir, "headless.exe", true);
        let exit = i32::try_from(HEADLESS_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
        assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
        // 命令は、翻訳する前の冷たい入口 (TargetProfile::translate_after) を参照実行器が、残りの全てを
        // V8 の上の翻訳したコードが実行した。冷たい所はわずか (1% 未満)。
        let (steps, compiled, interpreted) =
            (number(&translated.metrics, "steps"), number(&translated.metrics, "compiled"), number(&translated.metrics, "interpreted"));
        assert_eq!(compiled + interpreted, steps);
        assert!(interpreted > 0 && interpreted * 100 < steps, "参照実行器が {interpreted} / {steps} 命令");
        assert!(number(&translated.metrics, "translated") > 0);
        // 読み込んだ module はどれも、読み込みの中で一度 (TF を立てて) 呼び、V8 の遅延コンパイルを済ませた。
        assert_eq!(number(&translated.metrics, "first_calls"), number(&translated.metrics, "translated"));
    }

    /// `exe` を Node で `at` 命令まで動かして保存したときの、標準出力と保存のファイル。`save` は保存する実行の指定。
    fn saved_on_node(dir: &Path, exe: &str, at: u64, save: &[&str]) -> (Vec<u8>, PathBuf) {
        let file = dir.join("node.save");
        let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(exe)).arg(dir).args(save).arg("--save").arg(&file).arg(at.to_string()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        (output.stdout, file)
    }

    /// Node で途中まで動かした実行の全体を保存し、別のプロセスの Node (実行器を替える) とネイティブのホストで続けても、出力、終了コード、命令の数は
    /// 続けて動かした実行と同じ。
    #[test]
    fn a_run_saved_on_node_goes_on_in_another_process() {
        let dir = guests("saved");
        let whole = run(&dir, "headless.exe", false);
        let steps = number(&whole.metrics, "steps");
        let exit = i32::try_from(HEADLESS_EXIT).unwrap();
        for (save, reference) in [(&[][..], true), (&["--reference"][..], false)] {
            let (before, _) = saved_on_node(&dir, "headless.exe", steps / 2, save);
            let after = run_args(&dir, "node.save", reference, &["--open"]);
            assert_eq!(after.code, Some(exit));
            assert!(!before.is_empty() && !after.stdout.is_empty());
            assert_eq!(String::from_utf8_lossy(&[before, after.stdout].concat()), String::from_utf8_lossy(HEADLESS_GOLDEN));
            assert_eq!(number(&after.metrics, "steps"), steps);
        }
        let (_, file) = saved_on_node(&dir, "headless.exe", steps / 2, &[]);
        let native = Session::open(NativeHost::new(dir.clone()), Reference, &std::fs::read(file).unwrap(), &[], Flow::default()).map_err(|(error, _)| error).unwrap();
        let outcome = finished(native);
        assert_eq!((outcome.end, outcome.steps), (End::Exited { code: HEADLESS_EXIT, exception: None }, steps));
    }

    /// `session` を終わるまで動かした結果。
    fn finished(mut session: Session<NativeHost, Reference>) -> Outcome {
        loop {
            while session.output().is_some() {}
            match session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) {
                Advanced::Paused(paused, _) => session = paused,
                Advanced::Ended(ended) => return ended.outcome,
            }
        }
    }

    /// ネイティブのホストの一時間目に保存した実行を Node で続けると、時計は一時間目から進む (戻らず、そこまで眠りもしない)。
    #[test]
    fn a_native_run_goes_on_on_node_from_its_saved_time() {
        let dir = guests("saved-native");
        let hour = Instant::from_nanos(3_600_000_000_000);
        let mut host = NativeHost::new(dir.clone()).with_virtual_clock();
        host.sleep_until(hour);
        let Started::Running(session) = Session::start(host, Reference, HEADLESS, Options::default(), Flow::default()) else { panic!("起動で終わった") };
        let Advanced::Paused(mut session, _) = session.advance(Slice { steps: 50_000, wait: Wait::Sleep }) else { panic!("保存する前に終わった") };
        while session.output().is_some() {}
        std::fs::write(dir.join("native.save"), session.save().unwrap()).unwrap();
        let steps = finished(session).steps;
        let after = run_args(&dir, "native.save", false, &["--open"]);
        assert_eq!(after.code, Some(i32::try_from(HEADLESS_EXIT).unwrap()));
        assert_eq!(number(&after.metrics, "steps"), steps);
        let time = number(&after.metrics, "time_ns");
        assert!((hour.nanos()..2 * hour.nanos()).contains(&time), "{time}");
    }

    /// 保存する所より前に終わる実行と、保存でないファイルは、理由を告げて断る。
    #[test]
    fn a_run_that_ends_before_the_save_is_refused_on_node() {
        let dir = guests("unsaved");
        let run = |arguments: &[&str]| Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join("headless.exe")).arg(&dir).args(arguments).output().unwrap();
        let file = dir.join("never.save");
        let early = run(&["--save", file.to_str().unwrap(), "1000000000000", "--steps", "5000000000"]);
        assert!(!early.status.success() && !file.exists());
        assert!(String::from_utf8_lossy(&early.stderr).contains("error ended Exited"), "{}", String::from_utf8_lossy(&early.stderr));
        let other = run(&["--open"]);
        assert!(!other.status.success());
        assert!(String::from_utf8_lossy(&other.stderr).contains("error open State"), "{}", String::from_utf8_lossy(&other.stderr));
    }

    /// node/prof.mjs で計測した V8 の実行は、計測しない実行と同じ出力・終了コード・命令の数になり、
    /// 書いた記録 ("sake-prof 2") は閉じ忘れが無く、ゲストの命令を全て一度ずつ数え、V8 の読み込みと
    /// 初回呼び出し・Win32 API・kome の操作・ゲストの関数の枠、停止の出来事、--args の型の API の引数と
    /// 戻り値、(翻訳なら) 熱いブロックと翻訳の数を持つ。参照実行器でも同じ。
    #[test]
    fn a_profiled_v8_run_matches_the_plain_run_and_writes_a_profile() {
        let dir = guests("profiled");
        let plain = run(&dir, "headless.exe", false);
        for (engine, extra) in [("translated", &[][..]), ("reference", &["--reference"][..])] {
            let out = dir.join(format!("{engine}.sakeprof"));
            let output = Command::new("node")
                .arg(repository().join("node/prof.mjs"))
                .arg(wasm())
                .arg(dir.join("headless.exe"))
                .arg(&dir)
                .args(["-o", out.to_str().unwrap(), "--every", "2000", "--args", "kernel32!Write*", "--args-limit", "1"])
                .args(extra)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), plain.code, "{engine}: {stderr}");
            assert_eq!(output.stdout, plain.stdout, "{engine}");
            let steps: u64 = stderr.split("記録を").nth(1).and_then(|rest| rest.split(" (").nth(1)).and_then(|rest| rest.split(" 命令").next()).unwrap().parse().unwrap();
            assert_eq!(steps, number(&plain.metrics, "steps"), "{engine}");
            let text = std::fs::read_to_string(&out).unwrap();
            let profile = Profile::read(&text).unwrap();
            assert_eq!(profile.meta.unbalanced, 0, "{engine}");
            assert_eq!(profile.total_steps(), steps, "{engine}: 記録の命令の数");
            let has = |name: &str| profile.rows.iter().any(|row| row.stack.iter().any(|frame| frame == name));
            for name in ["[段] 起動", "[段] 実行", "[API] kernel32!WriteFile", "[kome] grant"] {
                assert!(has(name), "{engine}: {name} が無い");
            }
            assert!(profile.rows.iter().any(|row| row.stack.iter().any(|frame| frame.starts_with("[ゲスト] "))), "{engine}: ゲストの関数が無い");
            // --args の型の API だけ、一つにつき 1 回、引数と戻り値を記録する。
            let calls: Vec<&str> = profile.timeline.iter().filter_map(|timed| if let Mark::Call { api, .. } = &timed.mark { Some(api.as_str()) } else { None }).collect();
            assert!(calls.contains(&"kernel32!WriteFile"), "{engine}: {calls:?}");
            assert!(calls.iter().all(|api| api.starts_with("kernel32!Write")) && calls.iter().filter(|api| **api == "kernel32!WriteFile").count() == 1, "{engine}: {calls:?}");
            assert!(profile.timeline.iter().any(|timed| matches!(timed.mark, Mark::Stop { .. })), "{engine}: 停止が無い");
            if engine == "translated" {
                assert!(has("[段] 読み込み(instantiate)") && has("[段] 持ち上げ(SSA)"), "{text}");
                assert!(!profile.blocks.is_empty() && profile.stats.iter().any(|(key, value)| key == "jit.translated" && *value > 0), "{engine}: ブロックと翻訳の数が無い");
            }
        }
    }

    /// 同じプロセスで繰り返しても (ブロックの module のバイト列はいつも違え、V8 が機械語を使い回さない)、出力は
    /// Windows 実機と同じで、読み込んだ module の関数はどれも初回呼び出し (つなぎの module の warm) を済ませ、全て返る。
    #[test]
    fn fresh_block_bytes_run_the_same_as_windows() {
        let dir = guests("fresh");
        let fresh = run_args(&dir, "headless.exe", false, &["--repeat", "2"]);
        let exit = i32::try_from(HEADLESS_EXIT).unwrap();
        assert_eq!(fresh.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&fresh.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN).repeat(2));
        assert_eq!(number(&fresh.metrics, "first_calls"), number(&fresh.metrics, "translated"));
        assert_eq!(number(&fresh.metrics, "live_blocks"), 0);
    }

    /// 一つのプロセスに node/sake.mjs の写しが二つあっても (性能のゲートの前後の比較は変更前のリポジトリの
    /// sake.mjs も読み込む)、交互に作った fresh なバイト列は全て違い、どれも Wasm の module として読める。
    /// 写しごとに番号を数えると、変更前が変更後と同じバイト列を読み込み V8 の機械語を使い回して、変更前だけが
    /// 速く測れる (前後の比較が変更の無い PR でも 1.15 を超えた)。
    #[test]
    fn two_copies_of_the_node_host_never_make_the_same_fresh_bytes() {
        let host = repository().join("node/sake.mjs");
        let script = r#"
const [url] = process.argv.slice(1);
const { Sake: A } = await import(url + "?copy=a");
const { Sake: B } = await import(url + "?copy=b");
if (A === B) throw new Error("写しが一つしか読み込まれていない");
const empty = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
const seen = new Set();
for (let round = 0; round < 64; round++) {
  for (const Host of [A, B]) {
    const out = Host.prototype.fresh.call({}, empty);
    new WebAssembly.Module(out);
    const key = Buffer.from(out).toString("hex");
    if (seen.has(key)) throw new Error(`同じバイト列: ${key}`);
    seen.add(key);
  }
}
process.stdout.write(`${seen.size}
`);
"#;
        let output = Command::new("node")
            .args(["--input-type=module", "-e", script])
            .arg(url(&host))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "128");
    }

    /// 性能のゲートの前後の比較の子プロセス (`bench.mjs --ab`) は、背景のスレッドのある Node では測らずに失敗する
    /// (背景のコンパイル・GC の終わる時機で比が揺れ、変えていない PR が落ちる)。親は `--single-threaded` で動かす。
    #[test]
    fn the_ab_child_refuses_to_measure_with_background_threads() {
        let output = Command::new("node").arg(repository().join("node/bench.mjs")).args(["--ab", "sake_node.wasm", "guests", ".", "headless", "1"]).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--single-threaded"), "{}", String::from_utf8_lossy(&output.stderr));
    }

    /// 同じ Sake で翻訳した実行を繰り返しても、実行が終わるたびに module は全て JavaScript に
    /// 返り、次の実行は空いた番号を使い直す (V8 の module の数は実行の数につれて増えない)。
    #[test]
    fn repeated_translated_runs_return_every_module_to_javascript() {
        let dir = guests("repeat");
        let once = run_args(&dir, "headless.exe", false, &[]);
        let thrice = run_args(&guests("repeat-3"), "headless.exe", false, &["--repeat", "3"]);
        let exit = i32::try_from(HEADLESS_EXIT).unwrap();
        assert_eq!((once.code, thrice.code), (Some(exit), Some(exit)));
        assert_eq!(number(&once.metrics, "live_blocks"), 0);
        assert_eq!(number(&thrice.metrics, "live_blocks"), 0);
        assert!(number(&once.metrics, "block_slots") > 0);
        assert_eq!(number(&thrice.metrics, "block_slots"), number(&once.metrics, "block_slots"));
        // 同じ Sake を使い直しても、呼び出し・読み込みの数は最後の一回分である。
        for metric in ["block_calls", "module_count", "link_writes"] {
            assert!(number(&once.metrics, metric) > 0);
            assert_eq!(number(&thrice.metrics, metric), number(&once.metrics, metric), "{metric} が実行をまたいで累積した");
        }
    }

    /// 同じ番地に違う命令を置いた二つの実行ファイル (`A` は戻らない、`B` は終了コード 4 で終わる)。
    ///
    /// どちらも EAX を 5 にし、ECX を数えて 0x40100A の輪を 100 回回り (翻訳されてつながる)、0x40100D の
    /// ブロックへ抜ける。そこが `A` では EAX を増やして自分へ飛ぶ輪 (翻訳されてつなぎの表に置かれる)、
    /// `B` では EAX を減らして終わる。
    fn same_addresses() -> (Vec<u8>, Vec<u8>) {
        const HEAD: [u8; 13] = [0xB8, 5, 0, 0, 0, 0xB9, 100, 0, 0, 0, 0x49, 0x75, 0xFD];
        let a = [&HEAD[..], &[0x40, 0xEB, 0xFD]].concat();
        let b = [&HEAD[..], &[0x48]].concat();
        (sake_testkit::synth::program_after(&a, &[], &[]), sake_testkit::synth::program_after(&b, &[], &[]))
    }

    /// 同じ Sake で、ある実行を途中で止めた後に、同じ番地に違う命令を置いた実行ファイルを動かしても、
    /// 新しい Sake・参照実行器と同じ結果になる (前の実行の翻訳はつなぎの表から届かない。レビュー
    /// ada52fb7 §1 P1)。終わった後、つなぎの表に関数は残らない。
    #[test]
    fn a_stopped_run_leaves_no_code_for_the_next_run() {
        let dir = guests("lifetime");
        let (a, b) = same_addresses();
        std::fs::write(dir.join("a.exe"), a).unwrap();
        std::fs::write(dir.join("b.exe"), b).unwrap();
        let a_path = dir.join("a.exe");
        let a_path = a_path.to_str().unwrap();
        let after = run_args(&dir, "b.exe", false, &["--first", a_path, "2000", "--steps", "100000"]);
        let fresh = run_args(&dir, "b.exe", false, &["--steps", "100000"]);
        let reference = run_args(&dir, "b.exe", true, &["--steps", "100000"]);
        assert_eq!(reference.code, Some(4));
        assert_eq!(fresh.code, Some(4));
        assert_eq!(after.code, Some(4));
        assert!(number(&after.metrics, "translated") > 0, "B の輪が翻訳されていない (つなぎの表を引く経路を通らない)");
        assert_eq!(number(&after.metrics, "steps"), number(&reference.metrics, "steps"));
        for ran in [&after, &fresh] {
            assert_eq!(number(&ran.metrics, "live_blocks"), 0);
            assert_eq!(number(&ran.metrics, "linked_slots"), 0);
        }
    }

    /// 命令を書き換える試験のプログラムの入口と、その次の頁に置く、書き換えられるブロック。
    const ENTRY: u32 = sake_testkit::synth::BASE + 0x1000;
    const REWRITTEN: u32 = ENTRY + 0x1000;

    /// 入口に `first`、次の頁の [`REWRITTEN`] に `second` を置き、`first` の後で `second` へ移り、`second` の後は ZF が 0 の間 `first` の
    /// 7 バイト目へ戻り、最後に EDX を終了コードにするプログラムを、V8 と参照実行器で動かす。どちらも終了コード `exit` で終わることを
    /// 確かめて、V8 の実行を返す。
    fn rewritten(name: &str, [first, second]: [&[u8]; 2], exit: i32) -> Ran {
        let jump = |code: &mut Vec<u8>, opcode: &[u8], to: u32| {
            code.extend(opcode);
            let next = ENTRY.wrapping_add(u32::try_from(code.len()).unwrap()).wrapping_add(4);
            code.extend(to.wrapping_sub(next).to_le_bytes());
        };
        let mut code = first.to_vec();
        jump(&mut code, &[0xE9], REWRITTEN);
        code.resize(usize::try_from(REWRITTEN - ENTRY).unwrap(), 0xCC);
        code.extend(second);
        jump(&mut code, &[0x0F, 0x85], ENTRY + 7);
        code.extend([0x89, 0xD0]);
        let dir = guests(name);
        std::fs::write(dir.join("rewrite.exe"), sake_testkit::synth::self_modifying(&code)).unwrap();
        let translated = run(&dir, "rewrite.exe", false);
        let reference = run(&dir, "rewrite.exe", true);
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        translated
    }

    /// 周ごとに、ブロック B が別の頁のブロック C の即値を `cl` に書き換えて C へ移る。C は前の周でつないで
    /// あるので、書き込みでつなぎを外さないと C の古い翻訳へ移る (B の頁は変わらないので B は止まらない)。
    /// V8 のブロックでも参照実行器と同じ和 (1 + 2 + … + 20) で終わる。
    ///
    /// ```text
    /// +0:       mov ecx, 20
    /// +5:       xor edx, edx
    /// +7:       B: mov [C+2], cl
    /// +13:      jmp C
    /// +0x1000:  C: add edx, imm8
    /// +0x1003:  dec ecx
    /// +0x1004:  jnz B
    /// +0x100A:  mov eax, edx        ; 終了コード
    /// ```
    #[test]
    fn a_store_into_a_linked_block_on_another_page_runs_its_new_instruction() {
        let [a, b, c, d] = (REWRITTEN + 2).to_le_bytes();
        let translated = rewritten("rewrite", [&[0xB9, 20, 0, 0, 0, 0x31, 0xD2, 0x88, 0x0D, a, b, c, d], &[0x83, 0xC2, 0, 0x49]], 210);
        assert!(number(&translated.metrics, "translated") > 0, "輪が翻訳されていない");
    }

    /// つないで入ったブロック C が、自分の次の命令の即値を書き換える。書き込みは C の命令に照らすので、C はそこで止まり、書き換えた
    /// 後の命令を実行する (入口のブロック A は別の頁にあり、A に照らすと書き換えを見落とす)。C が書くのは、最後の 5 周に入るときの
    /// 一度だけで、それまでは A と C はつながったままである。答えは 195 × 1 + 5 × 5。
    ///
    /// ```text
    /// +0:       mov ecx, 200
    /// +5:       xor edx, edx
    /// +7:       A: lea ebx, [esp-64]
    /// +11:      mov esi, C+4
    /// +16:      cmp ecx, 5
    /// +19:      cmovz ebx, esi
    /// +22:      jmp C
    /// +0x1000:  C: mov [ebx], cl
    /// +0x1002:  add edx, 1
    /// +0x1005:  dec ecx
    /// +0x1006:  jnz A
    /// +0x100C:  mov eax, edx        ; 終了コード
    /// ```
    #[test]
    fn a_linked_block_that_rewrites_itself_runs_its_new_instruction() {
        let [a, b, c, d] = (REWRITTEN + 4).to_le_bytes();
        let first = [0xB9, 200, 0, 0, 0, 0x31, 0xD2, 0x8D, 0x5C, 0x24, 0xC0, 0xBE, a, b, c, d, 0x83, 0xF9, 5, 0x0F, 0x44, 0xDE];
        let translated = rewritten("rewrite-self", [&first, &[0x88, 0x0B, 0x83, 0xC2, 1, 0x49]], 220);
        assert!(number(&translated.metrics, "block_calls") < 100, "A と C がつながっていない: {}", translated.metrics);
    }

    /// 全てのブロックを baseline で訳しても (演算は sake_node.wasm の演算の口を呼び、掛け算と割り算の二語目は
    /// 受け口の jit_high が覚えた値で答える)、計算のゲストは参照実行器と同じ出力・終了コード・命令の数で終わる。
    #[test]
    fn baseline_v8_blocks_match_the_reference() {
        let dir = guests("baseline");
        let baseline = run_args(&dir, "compute.exe", false, &["--baseline"]);
        let reference = run(&dir, "compute.exe", true);
        assert_eq!((baseline.code, &baseline.stdout), (reference.code, &reference.stdout));
        assert_eq!(number(&baseline.metrics, "steps"), number(&reference.metrics, "steps"));
        assert!(number(&baseline.metrics, "helper_calls") > 1000, "演算の口を通っていない");
    }

    /// x64 のゲストは、Node では V8 で翻訳して動き、参照実行器と同じ出力・終了コード・命令の数で終わる。
    #[test]
    fn an_x64_guest_on_node_is_translated_and_ends_as_the_reference() {
        let dir = guests("x64");
        let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "x64cxx").unwrap();
        std::fs::write(dir.join(guest.file), guest.exe).unwrap();
        let translated = run(&dir, guest.file, false);
        let reference = run(&dir, guest.file, true);
        let exit = i32::try_from(guest.exit).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(translated.stdout, reference.stdout);
        assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
        assert!(number(&translated.metrics, "compiled") > 0, "翻訳したコードを実行していない");
    }

    #[test]
    fn the_window_scenario_on_node_matches_windows() {
        let dir = guests("window");
        let translated = run(&dir, "window.exe", false);
        let reference = run(&dir, "window.exe", true);
        let exit = i32::try_from(WINDOW_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(WINDOW_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    #[test]
    fn the_gdi_scenario_on_node_matches_windows() {
        let dir = guests("gdi");
        let translated = run(&dir, "gdi.exe", false);
        let reference = run(&dir, "gdi.exe", true);
        let exit = i32::try_from(GDI_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(GDI_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    #[test]
    fn the_input_scenario_on_node_matches_windows() {
        let dir = guests("input");
        let translated = run_args(&dir, "input.exe", false, &WESTERN);
        let reference = run_args(&dir, "input.exe", true, &WESTERN);
        let exit = i32::try_from(INPUT_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(INPUT_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    /// Node のホストで、GUI のシナリオ (描画・入力・音) が Windows 実機と同じ。音の装置の無い
    /// 設定 (--speakers none) は、音の行の他は同じ。
    #[test]
    fn the_gui_scenario_on_node_matches_windows() {
        let dir = guests("gui");
        let translated = run_args(&dir, "gui.exe", false, &WESTERN);
        let reference = run_args(&dir, "gui.exe", true, &WESTERN);
        let quiet = run_args(&dir, "gui.exe", false, &["--speakers", "none", "--codepage", "1252"]);
        let sound = |line: &&str| line.starts_with("sound.") || line.contains("msg=0x000003b");
        let quiet = String::from_utf8_lossy(&quiet.stdout).into_owned();
        let golden = String::from_utf8_lossy(GUI_GOLDEN).into_owned();
        assert_eq!(quiet.lines().filter(|line| !sound(line)).collect::<Vec<_>>(), golden.lines().filter(|line| !sound(line)).collect::<Vec<_>>());
        let exit = i32::try_from(GUI_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(GUI_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    /// Node のホストでも、音声のシナリオが Windows 実機と同じ。
    #[test]
    fn the_audio_scenario_on_node_matches_windows() {
        let dir = guests("audio");
        let translated = run(&dir, "audio.exe", false);
        let reference = run(&dir, "audio.exe", true);
        let exit = i32::try_from(sake_testkit::AUDIO_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::AUDIO_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    /// Node のホストでも、DirectDraw のシナリオが Windows 実機と同じ。
    #[test]
    fn the_ddraw_scenario_on_node_matches_windows() {
        let dir = guests("ddraw");
        let translated = run(&dir, "ddraw.exe", false);
        let reference = run(&dir, "ddraw.exe", true);
        let exit = i32::try_from(sake_testkit::DDRAW_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::DDRAW_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    /// Node のホストでも、計算のシナリオが Windows 実機と同じ。
    #[test]
    fn the_compute_scenario_on_node_matches_windows() {
        let dir = guests("compute");
        let translated = run(&dir, "compute.exe", false);
        let reference = run(&dir, "compute.exe", true);
        let exit = i32::try_from(sake_testkit::COMPUTE_EXIT).unwrap();
        assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::COMPUTE_GOLDEN));
        assert_eq!(translated.stdout, reference.stdout);
    }

    /// Node のホストの壁時計 (JavaScript の Date と getTimezoneOffset) でも、時計のシナリオが Windows 実機と同じ。
    #[test]
    fn the_clock_scenario_on_node_matches_windows() {
        let dir = guests("clock");
        let translated = run(&dir, "clock.exe", false);
        let exit = i32::try_from(sake_testkit::CLOCK_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::CLOCK_GOLDEN));
    }

    /// Node のホストの記憶域 (node:fs) でファイルの長さを変える (SetEndOfFile) 答えも Windows 実機と同じ。
    #[test]
    fn the_setend_scenario_on_node_matches_windows() {
        let dir = guests("setend");
        let translated = run(&dir, "setend.exe", false);
        let exit = i32::try_from(sake_testkit::SETEND_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::SETEND_GOLDEN));
    }

    /// Node のホストの記憶域 (node:fs) でディレクトリを作る・消す、ファイルを消す答えも Windows 実機と同じ。
    #[test]
    fn the_folders_scenario_on_node_matches_windows() {
        let dir = guests("folders");
        let translated = run(&dir, "folders.exe", false);
        let exit = i32::try_from(sake_testkit::FOLDERS_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::FOLDERS_GOLDEN));
        assert!(!dir.join("fold_a").exists() && !dir.join("fold_b").exists(), "作ったディレクトリは消えている");
    }

    /// Node のホストの記憶域 (node:fs) でファイルを移す・写す MoveFileA・MoveFileExA・CopyFileA の答えも Windows 実機と同じ。
    #[test]
    fn the_movecopy_scenario_on_node_matches_windows() {
        let dir = guests("movecopy");
        let translated = run(&dir, "movecopy.exe", false);
        let exit = i32::try_from(sake_testkit::MOVECOPY_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::MOVECOPY_GOLDEN));
        assert!(!dir.join("e.dir").exists() && !dir.join("b.tmp").exists(), "作ったものは消えている");
    }

    /// Node のホストの記憶域 (node:fs) でハードリンクを足し、数え、名前の間で移す答えも Windows 実機と同じ。
    #[test]
    fn the_hardlink_scenario_on_node_matches_windows() {
        let dir = guests("hardlink");
        let translated = run(&dir, "hardlink.exe", false);
        let exit = i32::try_from(sake_testkit::HARDLINK_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::HARDLINK_GOLDEN));
    }

    /// Node のホストの記憶域 (node:fs) でディレクトリの中を並べる FindFirstFileA・FindNextFileA も Windows 実機と同じ。
    #[test]
    fn the_findfile_scenario_on_node_matches_windows() {
        let dir = guests("findfile");
        let translated = run(&dir, "findfile.exe", false);
        let exit = i32::try_from(sake_testkit::FINDFILE_EXIT).unwrap();
        assert_eq!(translated.code, Some(exit));
        assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::FINDFILE_GOLDEN));
    }

    /// Node のホストも名前を Windows 実機の大文字の表で照合する (実ホストの fold_name と同じ表を sake_fold_unit で
    /// 使う): 932 の「ａｂ.txt」で、置いてある「ＡＢ.txt」を開ける。JavaScript の toLowerCase では同じになる
    /// Kelvin 記号 (U+212A) と k は Windows では別の名前なので、「k.txt」だけを置いて Kelvin 記号の名前は開けない
    /// (guest/namecase.golden)。
    #[test]
    fn node_names_are_matched_with_the_measured_upper_table() {
        use sake_testkit::synth::{Arg, Call, program};
        let dir = guests("fold");
        std::fs::write(dir.join("ＡＢ.txt"), b"wide").unwrap();
        std::fs::write(dir.join("k.txt"), b"k").unwrap();
        let open = |name: u32| Call::kernel32("CreateFileW", &[Arg::Data(name), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
        let wide = |text: &str| text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        for (name, code) in [("C:\\ａｂ.txt", 0), ("C:\\\u{212A}.txt", 2)] {
            let calls = [Call::kernel32("SetLastError", &[Arg::Value(5)]), open(0), Call::kernel32("GetLastError", &[])];
            std::fs::write(dir.join("fold.exe"), program(&calls, &wide(name))).unwrap();
            for reference in [false, true] {
                assert_eq!(run(&dir, "fold.exe", reference).code, Some(code), "{name} reference={reference}");
            }
        }
    }

    #[test]
    fn exiting_during_a_read_on_node_gives_the_same_run() {
        let dir = guests("exit-during-read");
        let translated = run(&dir, "exit_during_read.exe", false);
        let reference = run(&dir, "exit_during_read.exe", true);
        assert_eq!(translated.code, reference.code);
        assert_eq!(translated.stdout, reference.stdout);
        assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
    }

    /// `--bench` は標準出力の `BENCH-WAIT` の行に答えて (640, 600) をクリックし、クリックを待つゲストが進み、
    /// `BENCH-END` の行の後で駆動が止めて成功で終わる (翻訳したブロックと参照実行器で同じ)。
    #[test]
    fn the_node_bench_driver_clicks_through_a_wait() {
        let dir = guests("benchclick");
        for reference in [false, true] {
            let ran = run_args(&dir, "benchclick.exe", reference, &["--bench"]);
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                "window=0x00000001\r\nBENCH-WAIT 1 click\ndown x=0x00000280 y=0x00000258\r\nup x=0x00000280 y=0x00000258\r\nbenchclick: done\r\nBENCH-END\n"
            );
            assert_eq!(ran.code, Some(0));
        }
    }

    /// 場面の台本 `program` で `dir` の `exe` を node/stage.mjs に動かさせた、終了コードと標準エラー。報告は `dir` の report.txt。
    fn stage(dir: &Path, exe: &str, codepage: &str, program: &str) -> (Option<i32>, String) {
        let script = dir.join("program.txt");
        std::fs::write(&script, program).unwrap();
        let output = Command::new("node")
            .arg(repository().join("node/stage.mjs"))
            .arg(wasm())
            .arg(dir.join(exe))
            .arg(repository().join("target/fonts"))
            .arg(&script)
            .args([codepage, "1024x768"])
            .arg(dir.join("report.txt"))
            .output()
            .unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    }

    /// 同じものをネイティブのホストの仮想の時計と参照実行器で動かした報告。
    fn native_report(dir: &Path, exe: &str, program: &str) -> String {
        let mut files = sake_host_native::read_program(&dir.join(exe)).unwrap();
        files.fonts = sake_host_native::read_fonts(&repository().join("target/fonts")).unwrap();
        let mut host = NativeHost::new(dir.to_path_buf()).with_virtual_clock().with_scenes(Scenes::read(program).unwrap());
        let options = Options { step_limit: u64::MAX, code_page: CodePage::Western, screen: Screen::Xga, ..Options::default() };
        let outcome = files.with(|program| run_program(&mut host, &mut Reference, program, options)).unwrap();
        host.scenes().unwrap().report(outcome.end.stopped(), outcome.steps)
    }

    /// 場面の台本は、V8 の翻訳と JavaScript のホストでも、ネイティブのホストと同じ仮想の時刻に同じ画面へ着き、同じ命令の数で終わる。
    /// 隣の DLL と機械のフォントも同じものを使う。
    #[test]
    fn a_scene_program_on_node_reports_the_same_as_the_native_host() {
        let dir = guests("stage");
        for (name, bytes) in [("dll.exe", sake_testkit::DLL), ("dllbase.dll", sake_testkit::DLLBASE), ("dllmod.dll", sake_testkit::DLLMOD), ("textoutg.exe", sake_testkit::GUESTS.iter().find(|guest| guest.name == "textoutg").unwrap().exe)] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let screen = |name: &str, size: &str, within: u64| format!("{name} {size} 20 {within} {}", "20".repeat(2304));
        // 着くのを待たずにクリックする台本。ゲストが進んで台本が終わる。
        let click = "same 0 0 0\nwait 100\ndo click 640 600\nwait 50\n".to_owned();
        // クリックで描き変わった画面にもう一度着く台本と、着けない台本 (画面の違いの大きさが報告に出る)。
        let twice = format!("same 255 768 9999999\narrive {}\ndo click 30 30\nwait 200\narrive {}\n", screen("first", "160x120", 3000), screen("second", "160x120", 500));
        let strict = format!("same 0 0 0\nuntil {} 100 click 30 30\n", screen("never", "160x120", 900));
        let idle = "same 0 0 0\nwait 600000\n".to_owned();
        for (exe, program, ends) in [
            ("benchclick.exe", &click, "done\nstopped "),
            ("gui.exe", &twice, "\ndone\nstopped "),
            ("gui.exe", &strict, "late arrive never 違う升 "),
            ("dll.exe", &idle, "waiting wait\nexited\n"),
            ("textoutg.exe", &idle, "waiting wait\nexited\n"),
        ] {
            assert_eq!(stage(&dir, exe, "1252", program), (Some(0), String::new()), "{exe}");
            let report = std::fs::read_to_string(dir.join("report.txt")).unwrap();
            assert_eq!(report, native_report(&dir, exe, program), "{exe}");
            assert!(report.contains(ends), "{exe}: {report}");
        }
    }

    /// 台本・コードページ・画面の大きさのどれかが使えなければ、理由を書いて失敗し、報告を書かない。
    #[test]
    fn a_scene_program_that_is_not_one_is_refused_on_node() {
        let dir = guests("stage-refused");
        assert!(!dir.join("report.txt").exists());
        for (codepage, program, why) in [("1252", "arrive", "Error: "), ("437", "same 0 0 0\nwait 1\n", "コードページ 437")] {
            let (code, stderr) = stage(&dir, "headless.exe", codepage, program);
            assert_eq!(code, Some(1), "{stderr}");
            assert!(stderr.contains(why), "{stderr}");
            assert!(!dir.join("report.txt").exists());
        }
    }
}
