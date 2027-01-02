//! Node (V8) のホストで Linux のコマンド (静的リンクの i386・Arm64・x86-64) を動かす試験: 翻訳したブロックの答えを参照実行器に照らす。参照実行器の
//! 答えは、本物の Linux と sake-linux の試験で照らしてある。

#[cfg(test)]
mod command;
#[cfg(test)]
mod common;

#[cfg(test)]
mod linux {
    use std::process::{Command, Stdio};

    use sake_testkit::linux::{self as i386, arm64, x64};

    use super::command::{empty, script as script_output};
    use super::common::{WESTERN, number, repository, run_args, wasm};

    /// 標準入力。並べ替えも写しもできる、数の行。
    fn numbers() -> String {
        (0..3000u32).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n")
    }

    /// 三つの CPU のコマンドを、全てを訳した V8 と、冷たい所を参照実行器に任せる製品の形の V8 で動かすと、終わり方・命令の数・出力は
    /// 参照実行器と同じになる。
    #[test]
    fn every_linux_program_on_node_ends_as_the_reference() {
        let dir = empty("linux");
        let programs = [
            ("echo", [i386::ECHO, arm64::ECHO, x64::ECHO], "hello||sake  linux|日本語"),
            ("cat", [i386::CAT, arm64::CAT, x64::CAT], ""),
            ("sort", [i386::SORT, arm64::SORT, x64::SORT], ""),
            ("stack", [i386::STACK, arm64::STACK, x64::STACK], "one||three"),
            ("startup", [i386::STARTUP, arm64::STARTUP, x64::STARTUP], ""),
            ("fault", [i386::FAULT, arm64::FAULT, x64::FAULT], "read-null"),
            ("fault", [i386::FAULT, arm64::FAULT, x64::FAULT], "undefined"),
            ("fault", [i386::FAULT, arm64::FAULT, x64::FAULT], "divide"),
            ("fault", [i386::FAULT, arm64::FAULT, x64::FAULT], "deep"),
            ("fault", [i386::FAULT, arm64::FAULT, x64::FAULT], "exit"),
            ("transfer", [i386::TRANSFER, arm64::TRANSFER, x64::TRANSFER], "writev-over-end"),
            ("transfer", [i386::TRANSFER, arm64::TRANSFER, x64::TRANSFER], "read-to-end"),
        ];
        std::fs::write(dir.join("input"), numbers()).unwrap();
        let mut rows = String::new();
        for (name, exes, arguments) in programs {
            for (cpu, exe) in ["i386", "arm64", "x64"].into_iter().zip(exes) {
                std::fs::write(dir.join(format!("{cpu}-{name}")), exe).unwrap();
                rows += &format!("{cpu}-{name}\t{arguments}\n");
            }
        }
        std::fs::write(dir.join("rows"), &rows).unwrap();
        let script = r#"
import fs from "node:fs";
const [url, wasm, dir] = process.argv.slice(1);
const { Sake } = await import(url);
class Quiet extends Sake {
  imports() {
    return { ...super.imports(), host_console: (stream, ptr, len) => { this.said[stream].push(Buffer.from(this.bytes(ptr, len))); return 0; } };
  }
}
const sake = new Quiet(dir);
await sake.load(wasm);
const input = fs.readFileSync(`${dir}/input`);
let translated = 0;
for (const row of fs.readFileSync(`${dir}/rows`, "utf8").trimEnd().split("\n")) {
  const [name, words] = row.split("\t");
  const args = [`/tmp/${name}`, ...(words === "" ? [] : words.split("|"))];
  const ran = [{ translate: false }, { eager: true }, {}].map((options) => {
    sake.said = [[], []];
    const result = sake.runLinux(fs.readFileSync(`${dir}/${name}`), args, { ...options, input });
    translated += Number(result.report.translated ?? 0);
    const [out, err] = sake.said.map((parts) => Buffer.concat(parts));
    return `${result.code} ${result.report.end} ${result.report.steps} ${out.toString("hex")} ${err.toString("hex")}`;
  });
  if (ran[1] !== ran[0] || ran[2] !== ran[0]) throw new Error(`${row}: ${ran.join("\n")}`);
  process.stdout.write(`${name} ${words}\t${ran[0].slice(0, 100)}\n`);
}
process.stdout.write(`${translated > 500} ${sake.liveBlocks()} ${sake.linkedSlots()}\n`);
"#;
        let text = script_output(script, &[dir.as_os_str()]);
        let answers: Vec<&str> = text.lines().collect();
        assert_eq!(answers.last(), Some(&"true 0 0"), "翻訳した・残ったブロック・残ったつなぎ: {text}");
        assert_eq!(answers.len(), rows.lines().count() + 1);
        for (at, wanted) in [("arm64-fault read-null", "139 Signaled"), ("i386-fault undefined", "132 Signaled"), ("arm64-echo ", "0 Exited(0)"), ("x64-fault undefined", "132 Signaled")] {
            assert!(answers.iter().any(|line| line.starts_with(at) && line.contains(wanted)), "{at}: {text}");
        }
    }

    /// 標準入力はコマンドの標準入力の全てで、並べ替えはほぼ全ての命令が翻訳したコードの中で動く。
    #[test]
    fn a_sort_on_node_reads_the_standard_input() {
        let dir = empty("linux-sort");
        let mut sorted: Vec<String> = numbers().lines().map(str::to_owned).collect();
        sorted.sort();
        let wanted = sorted.join("\n") + "\n";
        for (name, exe) in [("i386", i386::SORT), ("arm64", arm64::SORT), ("x64", x64::SORT)] {
            std::fs::write(dir.join(name), exe).unwrap();
            std::fs::write(dir.join("input"), numbers()).unwrap();
            let metrics = dir.join(format!("{name}.json"));
            let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(name)).arg(&dir).arg("--linux")
                .env("SAKE_METRICS", &metrics).stdin(Stdio::from(std::fs::File::open(dir.join("input")).unwrap())).output().unwrap();
            assert_eq!((output.status.code(), String::from_utf8(output.stdout).unwrap()), (Some(0), wanted.clone()), "{}", String::from_utf8_lossy(&output.stderr));
            let metrics = std::fs::read_to_string(metrics).unwrap();
            let count = |key| number(&metrics, key);
            assert!(count("interpreted") * 50 < count("steps") && count("memory_calls") * 50 < count("steps"), "{metrics}");
        }
    }

    /// 動的リンカを持つ実行ファイルは、`--mount` で写したディレクトリの動的リンカ (ホストのシンボリックリンクを通しても) を
    /// 読んで動き、翻訳しても参照実行器と同じ出力になる。中身は読むときに取りに行く。
    #[test]
    fn a_dynamic_linux_program_runs_from_a_mounted_folder() {
        let dir = empty("linux-mounted");
        let guests = [("i386", i386::LOADER, i386::DYNAMIC), ("arm64", arm64::LOADER, arm64::DYNAMIC), ("x64", x64::LOADER, x64::DYNAMIC)];
        for (cpu, loader, dynamic) in guests {
            let libraries = dir.join(cpu);
            std::fs::create_dir_all(&libraries).unwrap();
            std::fs::write(libraries.join("loader"), loader).unwrap();
            let link = libraries.join("ld");
            if link.symlink_metadata().is_err() {
                std::os::unix::fs::symlink("loader", &link).unwrap();
            }
            std::fs::write(dir.join(cpu).join("program"), i386::interpreted(dynamic, &format!("/opt/{cpu}/ld")).unwrap()).unwrap();
            let mount = format!("/opt/{cpu}={}", libraries.to_str().unwrap());
            let program = format!("{cpu}/program");
            let [translated, reference] = [false, true].map(|reference| run_args(&dir, &program, reference, &["--mount", &mount, "--env", "SAKE=1", "--linux"]));
            let said = String::from_utf8(translated.stdout.clone()).unwrap();
            assert_eq!((translated.code, said.contains("image ")), (Some(42), true), "{cpu}: {said}");
            assert_eq!((reference.code, reference.stdout), (translated.code, translated.stdout), "{cpu}");
        }
    }

    /// `--cache` の実行が残した翻訳で、次の実行は訳し直さずに同じ出力になる。壊れた保存は読まずに訳し直す (64 ビットだけ)。
    #[test]
    fn translations_kept_by_a_run_serve_the_next_run() {
        let dir = empty("linux-cached");
        for (name, exe) in [("arm64", arm64::SORT), ("x64", x64::SORT)] {
            std::fs::write(dir.join(name), exe).unwrap();
            let cache = dir.join(format!("{name}.translations"));
            std::fs::remove_file(&cache).ok();
            std::fs::write(dir.join("input"), numbers()).unwrap();
            let metrics = dir.join(format!("{name}.json"));
            let run = || {
                let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(name)).arg(&dir).arg("--cache").arg(&cache).arg("--linux")
                    .env("SAKE_METRICS", &metrics).stdin(Stdio::from(std::fs::File::open(dir.join("input")).unwrap())).output().unwrap();
                (output.status.code(), output.stdout, number(&std::fs::read_to_string(&metrics).unwrap(), "translated"))
            };
            let first = run();
            assert!(first.2 > 0, "{name}: {first:?}");
            assert_eq!(run(), (first.0, first.1.clone(), 0), "{name}");
            std::fs::write(&cache, b"broken").unwrap();
            assert_eq!(run(), first, "{name}");
        }
    }

    /// 機械語 `code` だけの Arm64 の実行ファイル。
    fn arm64_program(code: &[u32]) -> Vec<u8> {
        const AT: u64 = 0x1_0000;
        let mut file = b"\x7FELF\x02\x01\x01".to_vec();
        file.resize(16, 0);
        let halves = |file: &mut Vec<u8>, values: &[u16]| file.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        let words = |file: &mut Vec<u8>, values: &[u32]| file.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        let longs = |file: &mut Vec<u8>, values: &[u64]| file.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        halves(&mut file, &[2, 183]);
        words(&mut file, &[1]);
        longs(&mut file, &[AT + 120, 64, 0]);
        words(&mut file, &[0]);
        halves(&mut file, &[64, 56, 1, 64, 0, 0]);
        words(&mut file, &[1, 5]);
        let size = u64::try_from(size_of_val(code)).unwrap().wrapping_add(120);
        longs(&mut file, &[0, AT, AT, size, size, 0x1000]);
        words(&mut file, code);
        file
    }

    /// この V8 の積和は一度丸めと確かめられ、不正確の印が立った後の積和は実行器の命令にする形で翻訳する。
    #[test]
    fn node_multiply_adds_are_probed() {
        // mov x1, #200; fmov d2, #1.0; fmov d3, #3.0; 0: fdiv d4, d2, d3; fmadd d0, d4, d4, d0; subs x1, x1, #1; b.ne 0; exit(0)
        let code = [0xD280_1901, 0x1E6E_1002, 0x1E61_1003, 0x1E63_1844, 0x1F44_0080, 0xF100_0421, 0x54FF_FFA1, 0xD280_0000, 0xD280_0BA8, 0xD400_0001];
        let dir = empty("linux-fused");
        std::fs::write(dir.join("fused"), arm64_program(&code)).unwrap();
        let metrics = dir.join("fused.json");
        let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join("fused")).arg(&dir).arg("--linux").env("SAKE_METRICS", &metrics).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
        let metrics = std::fs::read_to_string(metrics).unwrap();
        assert!(number(&metrics, "fused") > 0, "{metrics}");
    }

    /// getrandom の乱数は、実行ごとに違う。
    #[test]
    fn random_bytes_on_node_differ() {
        // sub sp, sp, 16; getrandom(sp, 16, 0); write(1, sp, 16); exit(0)
        let code = [
            0xD100_43FF, 0x9100_03E0, 0xD280_0201, 0xD280_0002, 0xD280_22C8, 0xD400_0001,
            0xD280_0020, 0x9100_03E1, 0xD280_0202, 0xD280_0808, 0xD400_0001,
            0xD280_0000, 0xD280_0BA8, 0xD400_0001,
        ];
        let dir = empty("linux-random");
        std::fs::write(dir.join("random"), arm64_program(&code)).unwrap();
        let [first, second] = [(); 2].map(|()| run_args(&dir, "random", false, &["--linux"]));
        assert_eq!([(first.code, first.stdout.len()), (second.code, second.stdout.len())], [(Some(0), 16); 2]);
        assert_ne!(first.stdout, second.stdout);
    }

    /// 一つの Sake で、32 ビットの Windows、Linux の i386・Arm64・x86-64、Mac の x86-64 を交互に動かしても、どれも単独の実行と同じ命令の数で終わる
    /// (CPU ごとの状態の記憶・つなぎの表・受け口が混ざらない)。
    #[test]
    fn every_processor_shares_one_host() {
        let dir = empty("linux-shared");
        let files = [("compute.exe", sake_testkit::COMPUTE.to_vec()), ("i386", i386::SORT.to_vec()), ("arm64", arm64::SORT.to_vec()), ("x64", x64::SORT.to_vec()), ("mac", sake_testkit::mac::float_loop().unwrap())];
        for (name, bytes) in &files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let script = r#"
import fs from "node:fs";
const [url, wasm, dir] = process.argv.slice(1);
const { Sake } = await import(url);
const sake = new Sake(dir, { quiet: true });
await sake.load(wasm);
const [windows, i386, arm64, x64, mac] = ["compute.exe", "i386", "arm64", "x64", "mac"].map((name) => fs.readFileSync(`${dir}/${name}`));
for (let round = 0; round < 3; round++) {
  const ran = [sake.run(windows, { codepage: 1252 }), sake.runLinux(i386, [`${dir}/i386`]), sake.runLinux(arm64, [`${dir}/arm64`]), sake.runLinux(x64, [`${dir}/x64`]), sake.runMac(mac, [`${dir}/mac`])];
  process.stdout.write(`${ran.map((one) => `${one.code} ${one.report.steps}`).join(" ")} ${sake.liveBlocks()} ${sake.linkedSlots()}\n`);
}
"#;
        let text = script_output(script, &[dir.as_os_str()]);
        let alone = [("compute.exe", &WESTERN[..]), ("i386", &["--linux"]), ("arm64", &["--linux"]), ("x64", &["--linux"]), ("mac", &["--mac"])].map(|(name, args)| {
            let ran = run_args(&dir, name, true, args);
            format!("{} {}", ran.code.unwrap(), number(&ran.metrics, "steps"))
        });
        assert_eq!(text, format!("{} 0 0\n", alone.join(" ")).repeat(3));
    }

    /// ELF でないものと、動かせない CPU の ELF は、動かさずに断る。
    #[test]
    fn other_files_on_node_are_refused() {
        let dir = empty("linux-refused");
        // (0xF3 は RISC-V)
        let mut other = arm64::ECHO.to_vec();
        other[18] = 0xF3;
        for (name, bytes) in [("text", b"#!/bin/sh\n".to_vec()), ("riscv", other)] {
            std::fs::write(dir.join(name), bytes).unwrap();
            let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(name)).arg(&dir).arg("--linux").output().unwrap();
            assert_eq!((output.status.code(), output.stdout.is_empty()), (Some(1), true), "{name}");
        }
    }
}
