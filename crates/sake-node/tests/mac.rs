//! Node (V8) のホストで Mac のコマンド (静的リンクの x86-64) を動かす試験: 64 ビットのブロックと、その受け口・つなぎの module・
//! 幅ごとの組 (node/sake.mjs の makeSide) を、本物の macOS の答えと参照実行器に照らす。

#[cfg(test)]
mod common;

#[cfg(test)]
mod mac {
    use std::path::PathBuf;
    use std::process::Command;

    use super::common::{WESTERN, number, repository, run_args, url, wasm};

    /// 試験の名前のディレクトリ。
    fn empty(name: &str) -> PathBuf {
        let dir = repository().join("target/node-test").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 記録された Mac の実行ファイルの全てを、全てのブロックを訳した V8 と、冷たい所を参照実行器に任せる製品の形の V8 で動かすと、
    /// 本物の macOS と同じ出力と終わり方になる。対応範囲の外だと答えて止まる四つは、どちらでも同じ理由で止まる。
    #[test]
    fn every_mac_program_on_node_ends_as_on_macos() {
        const OUTSIDE: [&str; 4] = ["start-at-header", "with-linker", "with-linker-flags-4", "with-linker-flags-85"];
        let dir = empty("mac");
        let files = sake_testkit::mac::files().unwrap();
        for (index, (_, file, _)) in files.iter().enumerate() {
            std::fs::write(dir.join(index.to_string()), file).unwrap();
        }
        // 終わり方は、名前の付いた終わりなら記録の書き方 (exit・signal・errno)、他は始めの語。出力は十六進。
        let script = r#"
import fs from "node:fs";
const [url, wasm, dir, count] = process.argv.slice(1);
const { Sake } = await import(url);
class Quiet extends Sake {
  imports() {
    return { ...super.imports(), host_console: (_stream, ptr, len) => { this.said.push(Buffer.from(this.bytes(ptr, len))); return 0; } };
  }
}
const sake = new Quiet(dir);
await sake.load(wasm);
let translated = 0;
for (let index = 0; index < Number(count); index++) {
  const file = fs.readFileSync(`${dir}/${index}`);
  const ran = [true, false].map((eager) => {
    sake.said = [];
    const result = sake.runMac(file, ["/private/tmp/a"], { eager, stepLimit: 100_000n });
    if (eager) translated += Number(result.report.translated);
    return `${result.code}\t${result.report.end}\t${Buffer.concat(sake.said).toString("hex")}`;
  });
  if (ran[0] !== ran[1]) throw new Error(`${index}: ${ran.join(" と ")}`);
  process.stdout.write(`${ran[0]}\n`);
}
process.stdout.write(`${translated} ${sake.liveBlocks()} ${sake.linkedSlots()}\n`);
"#;
        let output = Command::new("node").args(["--input-type=module", "-e", script]).arg(url(&repository().join("node/sake.mjs"))).arg(wasm()).arg(&dir).arg(files.len().to_string()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        let mut lines = text.lines();
        let mut outside = Vec::new();
        for ((name, _, expected), line) in files.iter().zip(&mut lines) {
            let words: Vec<&str> = line.split('\t').collect();
            let [code, end, out] = words[..] else { panic!("{name}: {line}") };
            let answer = if end.starts_with("Exited") {
                format!("exit {code}")
            } else if end.starts_with("Signaled") {
                format!("signal {}", code.parse::<u32>().unwrap() - 128)
            } else if end == "Refused(NotExecutable)" {
                "errno 8".to_owned()
            } else if end == "Refused(OtherProcessor)" {
                "errno 86".to_owned()
            } else if end == "Refused(BadTable)" {
                "errno 88".to_owned()
            } else {
                assert!(end.starts_with("Unsupported("), "{name}: {end}");
                outside.push(*name);
                continue;
            };
            assert_eq!(format!("{answer} {out}").trim_end(), *expected, "{name}");
        }
        assert_eq!(outside, OUTSIDE);
        let counts: Vec<u32> = lines.next().unwrap().split(' ').map(|word| word.parse().unwrap()).collect();
        assert!(counts[0] > 400 && counts[1..] == [0, 0], "翻訳した数・残ったブロック・残ったつなぎ: {counts:?}");
        assert_eq!(lines.next(), None);
    }

    /// 整数と倍精度のループは、V8 でもほぼ全ての命令が翻訳したコードの中で動き、途中のどこで止めても参照実行器と同じ命令の数・同じ
    /// 出力になる。頁の初めの一回を除いて、メモリのアクセスは Rust へ戻らない (速い経路の表が V8 のブロックから見える)。
    #[test]
    fn a_mac_loop_on_node_stays_translated() {
        let dir = empty("mac-loop");
        std::fs::write(dir.join("loop"), sake_testkit::mac::float_loop().unwrap()).unwrap();
        for steps in ["77777", "1000000"] {
            let translated = run_args(&dir, "loop", false, &["--steps", steps, "--mac"]);
            let reference = run_args(&dir, "loop", true, &["--steps", steps, "--mac"]);
            assert_eq!((translated.code, &translated.stdout), (reference.code, &reference.stdout));
            assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
            if steps == "1000000" {
                assert_eq!((translated.code, translated.stdout.len()), (Some(0), 32));
                let count = |key| number(&translated.metrics, key);
                assert!(count("interpreted") * 100 < count("steps"), "{}", translated.metrics);
                assert!(count("memory_calls") * 100 < count("steps"), "{}", translated.metrics);
                // 輪の中のブロックはつながり、呼び口へは実行量の区切りと外れたときしか戻らない。
                assert!(count("block_calls") < 100, "{}", translated.metrics);
                assert_eq!(count("first_calls"), count("translated"));
                assert_eq!((count("live_blocks"), count("linked_slots")), (0, 0));
            }
        }
    }

    /// 呼び出しと戻りで三つのブロックを渡り、まだ触れていないスタックの頁を読むだけのループは、ブロックがつながり、読んだ頁が速い経路の表に載るので、
    /// 呼び口へもメモリの受け口へもほとんど戻らない。
    #[test]
    fn linked_calls_on_node_stay_in_translated_code() {
        // mov ecx, 0x2000; L: call F; dec ecx; jnz L; exit(0); F: add eax, [rsp + rcx * 4 - 0x9000]; ret
        let code = [0xB9, 0, 0x20, 0, 0, 0xE8, 13, 0, 0, 0, 0xFF, 0xC9, 0x75, 0xF7, 0x31, 0xFF, 0xB8, 1, 0, 0, 2, 0x0F, 5, 0x03, 0x84, 0x8C, 0, 0x70, 0xFF, 0xFF, 0xC3];
        let dir = empty("linked");
        std::fs::write(dir.join("linked"), sake_testkit::mac::program(&code, &[]).unwrap()).unwrap();
        let translated = run_args(&dir, "linked", false, &["--mac"]);
        let reference = run_args(&dir, "linked", true, &["--mac"]);
        let count = |key| number(&translated.metrics, key);
        assert_eq!((translated.code, reference.code), (Some(0), Some(0)));
        assert_eq!(count("steps"), number(&reference.metrics, "steps"));
        assert!(count("steps") > 5 * 0x2000 && count("block_calls") < 200 && count("memory_calls") < 200, "{}", translated.metrics);
    }

    /// Wasm の一つの命令で書けない演算 (64 ビットの積の上の半分) を、V8 のブロックが受け口を通して呼ぶ。
    #[test]
    fn a_wide_product_on_node_is_computed_by_the_host() {
        let value = 0xFEDC_BA98_7654_3210_u64;
        // 始めの RAX は value。mul rax; push rdx; write(1, rsp, 8); exit(0)
        let code = [0x48, 0xF7, 0xE0, 0x52, 0x48, 0x89, 0xE6, 0xBF, 1, 0, 0, 0, 0xBA, 8, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5, 0x31, 0xFF, 0xB8, 1, 0, 0, 2, 0x0F, 5];
        let dir = empty("product");
        std::fs::write(dir.join("product"), sake_testkit::mac::program(&code, &[(0, value)]).unwrap()).unwrap();
        let ran = run_args(&dir, "product", false, &["--eager", "--mac"]);
        let high = (u128::from(value) * u128::from(value)).to_le_bytes()[8..].to_vec();
        assert_eq!((ran.code, ran.stdout), (Some(0), high));
        assert!(number(&ran.metrics, "helper_calls") > 0, "{}", ran.metrics);
    }

    /// 一つの Sake で 32 ビットの Windows と 64 ビットの Mac の実行を交互に続けても、どれも単独の実行と同じ結果になる (幅ごとの状態の
    /// 記憶・つなぎの表・受け口が混ざらない)。
    #[test]
    fn narrow_and_wide_runs_share_one_host() {
        let dir = empty("shared");
        std::fs::write(dir.join("compute.exe"), sake_testkit::COMPUTE).unwrap();
        std::fs::write(dir.join("loop"), sake_testkit::mac::float_loop().unwrap()).unwrap();
        let script = r#"
import fs from "node:fs";
const [url, wasm, dir] = process.argv.slice(1);
const { Sake } = await import(url);
const sake = new Sake(dir, { quiet: true });
await sake.load(wasm);
// 読めない module なら断り、組は前のまま。
const side = sake.side;
if (sake.imports().jit_wide(0, 1, 0, 1) !== -1 || sake.side !== side) throw new Error("断られた組に替わった");
const [windows, mac] = ["compute.exe", "loop"].map((name) => fs.readFileSync(`${dir}/${name}`));
for (let round = 0; round < 3; round++) {
  const narrow = sake.run(windows, { codepage: 1252 });
  const wide = sake.runMac(mac, ["loop"]);
  process.stdout.write([narrow, wide].map((ran) => `${ran.code} ${ran.report.steps} ${ran.report.translated} ${ran.linkWrites > 0} ${sake.liveBlocks()}`).join(" / ") + "\n");
}
"#;
        let output = Command::new("node").args(["--input-type=module", "-e", script]).arg(url(&repository().join("node/sake.mjs"))).arg(wasm()).arg(&dir).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|line| *line == lines[0]), "{text}");
        let steps = |metrics: &str| number(metrics, "steps").to_string();
        let narrow = run_args(&dir, "compute.exe", true, &WESTERN);
        let wide = run_args(&dir, "loop", true, &["--mac"]);
        let words: Vec<&str> = lines[0].split([' ', '/']).filter(|word| !word.is_empty()).collect();
        assert_eq!([words[0], words[1], words[3], words[4]], [&narrow.code.unwrap().to_string(), &steps(&narrow.metrics), "true", "0"], "{text}");
        assert_eq!([words[5], words[6], words[8], words[9]], [&wide.code.unwrap().to_string(), &steps(&wide.metrics), "true", "0"], "{text}");
    }
}
