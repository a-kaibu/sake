//! Native の翻訳時間を同じ合成入力で比較する。V8 への読み込みやゲストの実行は含まない。
//!
//! 全 12 入力 (4・16・64 命令、それぞれ算術・読み出し算術・読み書き算術・同じ読み出し):
//! `cargo bench -p sake-wasm --bench translation --locked -- --pipeline=changed > after.tsv`
//! 一つの入力: `cargo bench -p sake-wasm --bench translation --locked -- --pipeline=changed --case=alu --length=64`
//!
//! 旧版でも使う公開 API だけを呼ぶ。同じこのファイルを旧版の `crates/sake-wasm/benches/` へ
//! コピーし、Cargo.toml に `[[bench]]`、`name = "translation"`、`harness = false` を追記する。
//! 二度目の簡約が条件付きの版同士では両方 `--pipeline=changed` を使う。同じ Rust 版・native target・
//! profile・入力・測定時間で、ビルドや他の測定を並行させずに走らせる。
//!
//! `always` は lift → simplify → dedupe → simplify → emit、`changed` は重複ロードが
//! 減った場合だけ二度目の simplify を行う。`always` は二度の簡約の費用を調べる診断用。
//! 同じ source を旧版でも使うため、どちらも公開 dedupe API の無変更時の複製を含む。新版の
//! 本番だけが省くこの複製の効果は本 benchmark には含めず、Node の実ゲスト測定で確かめる。
//! 個別 stage は同じ入力 IR を独立に繰り返す。`simplify_again_ns` は常に測る診断値であり、
//! `second_pass=false` の通し処理には含まれない。`pipeline_ns` は選んだ通し処理そのものを
//! 別に測る値なので、個別 stage の列とは足し合わせない。module の頭は入力ごとに一つ作って使い回し、
//! 初回の頭の生成は測定に含めない。その費用は Node の実ゲスト測定に含まれる。
//!
//! 各測定で 200 回の準備実行の後、50 回ずつまとめて既定の 400 ms 以上測り、1 回あたりの
//! ナノ秒 (生成物の解放を含む平均) を TSV で出す。`--millis=100` などで時間を変更できる。
//! 長い列は値と状態復元の処理量を調べる合成入力で、実ゲームを代表しない。

use sake_cpu::exec::BlockLimit;
use sake_meter::Off;
use std::hint::black_box;
use std::time::{Duration, Instant};

use sake_harness::Code;
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::Block;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_wasm::head::{Head, Imports};

const BASE: u32 = 0x1000;
const CASES: [(&str, &[u8]); 4] = [
    ("alu", &[0x01, 0xC8]),           // add eax, ecx
    ("memory", &[0x03, 0x45, 0x04]),  // add eax, [ebp+4]
    ("store", &[0x01, 0x45, 0x04]),   // add [ebp+4], eax
    ("repeated_load", &[0x8B, 0x45, 0x04]), // mov eax, [ebp+4]
];

#[derive(Clone, Copy)]
enum Pipeline {
    Always,
    Changed,
}

impl Pipeline {
    const fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Changed => "changed",
        }
    }

    const fn second(self, simple: &Block, deduped: &Block) -> bool {
        matches!(self, Self::Always) || simple.effects.len() != deduped.effects.len()
    }
}

struct Options {
    pipeline: Pipeline,
    millis: u64,
    case: Option<String>,
    length: Option<usize>,
    smoke: bool,
}

impl Options {
    fn parse() -> Result<Self, String> {
        let mut options = Self { pipeline: Pipeline::Changed, millis: 400, case: None, length: None, smoke: false };
        let mut measuring = false;
        for arg in std::env::args_os().skip(1) {
            let arg = arg.into_string().map_err(|arg| format!("引数が UTF-8 でない: {}", arg.display()))?;
            if arg == "--test" {
                options.smoke = true;
                continue;
            }
            if let Some(pipeline) = arg.strip_prefix("--pipeline=") {
                options.pipeline = match pipeline {
                    "always" => Pipeline::Always,
                    "changed" => Pipeline::Changed,
                    other => return Err(format!("unknown pipeline: {other}")),
                };
            } else if let Some(millis) = arg.strip_prefix("--millis=") {
                options.millis = millis.parse().map_err(|error| format!("invalid millis: {error}"))?;
                if options.millis == 0 {
                    return Err("millis must be greater than zero".into());
                }
            } else if let Some(name) = arg.strip_prefix("--case=") {
                if !CASES.iter().any(|(known, _)| *known == name) {
                    return Err(format!("unknown case: {name}"));
                }
                options.case = Some(name.into());
            } else if let Some(length) = arg.strip_prefix("--length=") {
                let length = length.parse().map_err(|error| format!("invalid length: {error}"))?;
                if ![4, 16, 64].contains(&length) {
                    return Err("length must be 4, 16 or 64".into());
                }
                options.length = Some(length);
            } else if arg != "--bench" {
                return Err(format!("unknown argument: {arg}"));
            }
            measuring = true;
        }
        // harness=false の cargo test は引数なしでも起動する。測定は --bench または明示した
        // 測定オプションがある場合だけ行い、test では全入力の生成を一度ずつ確かめる。
        options.smoke |= !measuring;
        Ok(options)
    }
}

fn timed<T>(options: &Options, mut make: impl FnMut() -> T) -> u128 {
    if options.smoke {
        black_box(make());
        return 0;
    }
    for _ in 0..200 {
        black_box(make());
    }
    let duration = Duration::from_millis(options.millis);
    let start = Instant::now();
    let mut count = 0u64;
    loop {
        for _ in 0..50 {
            black_box(make());
            count = count.saturating_add(1);
        }
        if start.elapsed() >= duration {
            break;
        }
    }
    start.elapsed().as_nanos().checked_div(u128::from(count)).unwrap_or(0)
}

fn lifted(bytes: &[u8]) -> Block {
    lift(&mut Code { base: BASE, bytes }, BASE, None, BlockLimit::MAX)
}

/// 両 revision にある公開 API だけで、選んだ処理順を比較する (無変更時の複製を含む)。
fn pipeline(head: &Head, bytes: &[u8], mode: Pipeline) -> Option<Vec<u8>> {
    let simple = simplify(&lifted(bytes));
    let deduped = dedupe_loads(&simple);
    let block = if mode.second(&simple, &deduped) { simplify(&deduped) } else { simple };
    sake_wasm::tier::module(head, &block)
}

/// 公開の翻訳の入口を通る処理 (持ち上げ・最適化・生成)。節の領域の使い回しは実行統括だけが行う。
fn production(head: &Head, bytes: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let mut code = Code { base: BASE, bytes };
    let prepared = sake_wasm::tier::prepare(&mut code, BASE, None, BlockLimit::MAX, &mut Off);
    let wasm = sake_wasm::tier::module(head, &prepared.block)?;
    Some((wasm, prepared.block.nodes.len(), prepared.block.effects.len()))
}

fn measure(name: &str, length: usize, bytes: &[u8], options: &Options) -> Result<(), String> {
    let head = Head::new(Imports::Memory);
    let raw = lifted(bytes);
    if raw.steps.len() != length {
        return Err(format!("{name}: expected {length} instructions, got {}", raw.steps.len()));
    }
    let simple = simplify(&raw);
    let deduped = dedupe_loads(&simple);
    let second_pass = options.pipeline.second(&simple, &deduped);
    let final_ir = if second_pass { simplify(&deduped) } else { simple.clone() };
    let wasm = sake_wasm::tier::module(&head, &final_ir).ok_or_else(|| format!("{name}: module rejected"))?;
    if pipeline(&head, bytes, options.pipeline).as_ref() != Some(&wasm) {
        return Err(format!("{name}: stage and pipeline outputs differ"));
    }
    let lift_ns = timed(options, || lifted(black_box(bytes)));
    let simplify_ns = timed(options, || simplify(black_box(&raw)));
    let dedupe_ns = timed(options, || dedupe_loads(black_box(&simple)));
    let simplify_again_ns = timed(options, || simplify(black_box(&deduped)));
    let emit_ns = timed(options, || sake_wasm::tier::module(&head, black_box(&final_ir)));
    let pipeline_ns = timed(options, || pipeline(&head, black_box(bytes), options.pipeline));
    let production_ns = timed(options, || production(&head, black_box(bytes)));
    let Some((production_wasm, production_nodes, production_effects)) = production(&head, bytes) else {
        return Err(format!("{name}: production module rejected"));
    };
    println!(
        "{}\t{name}\t{length}\t{}\t{}\t{}\t{}\t{second_pass}\t{lift_ns}\t{simplify_ns}\t{dedupe_ns}\t{simplify_again_ns}\t{emit_ns}\t{pipeline_ns}\t{production_nodes}\t{production_effects}\t{}\t{production_ns}",
        options.pipeline.name(), raw.nodes.len(), final_ir.nodes.len(), final_ir.effects.len(), wasm.len(), production_wasm.len(),
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let options = Options::parse()?;
    println!("# native target={}-{} pipeline={} millis={} smoke={}", std::env::consts::ARCH, std::env::consts::OS, options.pipeline.name(), options.millis, options.smoke);
    println!("pipeline\tcase\tinstructions\traw_nodes\tfinal_nodes\teffects\twasm_bytes\tsecond_pass\tlift_ns\tsimplify_ns\tdedupe_ns\tsimplify_again_ns\temit_ns\tpipeline_ns\tproduction_nodes\tproduction_effects\tproduction_wasm_bytes\tproduction_ns");
    for length in [4usize, 16, 64] {
        if options.length.is_some_and(|chosen| chosen != length) {
            continue;
        }
        for (name, instruction) in CASES {
            if options.case.as_deref().is_some_and(|chosen| chosen != name) {
                continue;
            }
            measure(name, length, &instruction.repeat(length), &options)?;
        }
    }
    Ok(())
}
