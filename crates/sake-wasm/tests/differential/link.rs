//! つなぎ: ブロックが Next で抜ける EIP のブロックへ、ホストへ返らずに末尾呼び出しで移る。どの実行量・
//! 境界でも、つないだブロックが書き込みでほかのつないだブロック (別名の頁からも) や自分の命令を変えても、
//! 参照実行器と同じに動く。

use sake_cpu::exec::BlockLimit;
use sake_cpu::Reg;
use sake_cpu::exec::{Bus, Exit, Gate};
use sake_cpu::inst::Trap;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasm::TargetProfile;
use sake_wasm::region::Regions;
use sake_wasmi::Wasmi;

use super::harness::{ALIAS, CODE, Links, Ram, jit, program, same_for};

mod slots;
use self::slots::put_loop;

/// `at` にある `len` バイトの分岐 (最後の 4 バイトが相対の位置) から `to` への位置。
fn rel32(at: u32, len: u32, to: u32) -> [u8; 4] {
    to.wrapping_sub(at.wrapping_add(len)).to_le_bytes()
}

/// `at` から `to` への `jmp rel32` (5 バイト)。
fn jmp(at: u32, to: u32) -> [u8; 5] {
    let [a, b, c, d] = rel32(at, 5, to);
    [0xE9, a, b, c, d]
}

/// `ram` の `at` にバイトを置く (ゲストの書き込みと同じ経路で、世代も進める)。
fn put(ram: &mut Ram, at: u32, bytes: &[u8]) {
    ram.store(at, bytes).unwrap();
}

/// 呼び出し・戻り (間接)・条件分岐・レジスタへの間接の分岐を含む 50 周の繰り返し:
///
/// ```text
/// CODE+0:  mov ecx, 50
/// CODE+5:  call f          ; 周の先頭
/// CODE+10: dec ecx
/// CODE+11: jnz CODE+5
/// CODE+13: mov eax, CODE+23
/// CODE+18: jmp eax
/// CODE+20: f: add edx, ecx
/// CODE+22: ret
/// CODE+23: hlt
/// ```
fn calls_and_returns() -> [u8; 24] {
    let end = (CODE + 23).to_le_bytes();
    [
        0xB9, 50, 0, 0, 0, 0xE8, 10, 0, 0, 0, 0x49, 0x75, 0xF8, 0xB8, end[0], end[1], end[2], end[3], 0xFF, 0xE0, 0x01, 0xCA, 0xC3, 0xF4,
    ]
}

/// 全ての実行量で、つないだブロックの繰り返しが参照実行器と同じ所で止まる。終わりまで走らせると、
/// ホストからの呼び出しは周の数よりずっと少ない (ブロックからブロックへ直に移った)。
#[test]
fn chained_calls_returns_and_jumps_match_at_every_budget() {
    let (ram, cpu) = program(&calls_and_returns());
    let mut translator = jit(Limits::DEFAULT);
    for budget in 0..=260 {
        same_for(&mut translator, &ram, cpu, None, budget);
    }
    let before = translator.stats().calls;
    let (ran, after) = same_for(&mut translator, &ram, cpu, None, 1000);
    assert_eq!(ran.exit, Exit::Trap(Trap::Privileged));
    assert_eq!(after.reg(Reg::Edx), (1..=50).sum::<u32>());
    let calls = translator.stats().calls.wrapping_sub(before);
    // 50 周 × 3 ブロック (呼び出し・f・戻った先) を、つながなければ 150 回以上呼ぶ。
    assert!(calls < 10, "ホストから {calls} 回呼んだ");
}

/// 境界の中の EIP へは、つないだブロックからも移らない (前の実行でつないだブロックがあっても)。
#[test]
fn a_gate_stops_chained_blocks() {
    let (ram, cpu) = program(&calls_and_returns());
    let mut translator = jit(Limits::DEFAULT);
    same_for(&mut translator, &ram, cpu, None, 1000);
    let f = CODE + 20;
    for budget in [3, 4, 50, 1000] {
        let (ran, stopped) = same_for(&mut translator, &ram, cpu, Some(Gate { first: f, last: f }), budget);
        if budget > 3 {
            assert_eq!((ran.exit, stopped.eip), (Exit::Gate(f), f));
        }
    }
}

/// 周ごとに、ブロック B が別の頁のブロック C の即値を書き換え (`write` へ、`cl` を)、C へ移る。C は前の周で
/// つないである。B の書き込みでつなぎを外さないと、C の古い翻訳へ移ってしまう。
///
/// `a` (CODE) から B へ、B から C へ、C から B へ: `mov ecx, 5`; B: `mov [write], cl; jmp C`;
/// C: `add edx, imm8; dec ecx; jnz B; hlt`。
fn rewrites_the_next_block(b: u32, c: u32, write: u32) -> (Ram, sake_cpu::Cpu) {
    let (mut ram, cpu) = program(&[0xB9, 5, 0, 0, 0]);
    put(&mut ram, CODE + 5, &jmp(CODE + 5, b));
    let [w0, w1, w2, w3] = write.to_le_bytes();
    put(&mut ram, b, &[0x88, 0x0D, w0, w1, w2, w3]);
    put(&mut ram, b.wrapping_add(6), &jmp(b.wrapping_add(6), c));
    let [r0, r1, r2, r3] = rel32(c.wrapping_add(4), 6, b);
    put(&mut ram, c, &[0x83, 0xC2, 0x00, 0x49, 0x0F, 0x85, r0, r1, r2, r3, 0xF4]);
    (ram, cpu)
}

/// 書き換えられた C を、書き換えた後の即値で走らせる (5 + 4 + 3 + 2 + 1)。
fn runs_the_rewritten_block(ram: &Ram, cpu: sake_cpu::Cpu) {
    let mut translator = jit(Limits::DEFAULT);
    for budget in 0..=40 {
        same_for(&mut translator, ram, cpu, None, budget);
    }
    let (ran, after) = same_for(&mut translator, ram, cpu, None, 1000);
    assert_eq!((ran.exit, after.reg(Reg::Edx)), (Exit::Trap(Trap::Privileged), 15));
}

#[test]
fn a_chained_store_into_another_linked_block_unlinks_it() {
    let c = CODE + 0x1000;
    let (ram, cpu) = rewrites_the_next_block(CODE + 0x10, c, c.wrapping_add(2));
    runs_the_rewritten_block(&ram, cpu);
}

/// 同じ実体の別名の頁から書いても、つないだブロックの頁の書き込みとして外す。
#[test]
fn a_chained_store_through_an_alias_unlinks_the_block_it_rewrites() {
    let c = CODE + 0x10;
    let (mut ram, cpu) = rewrites_the_next_block(CODE + 0x1000, c, ALIAS + 0x12);
    ram.alias = Some(sake_harness::Alias { page: ALIAS, of: CODE });
    runs_the_rewritten_block(&ram, cpu);
}

/// つないで移ったブロックが自分の次の命令を書き換えると、書き換えた後の命令を実行する (書き込みは、
/// 入口のブロックではなく、走っているブロックの命令に照らす)。
///
/// ```text
/// CODE+0:      mov ecx, 5; jmp L
/// L=CODE+0x10: sub esi, 0x1000; dec ecx; jz end; jmp B
/// end:         hlt
/// B=CODE+0x1000: mov byte [esi], 0x40; nop; jmp L
/// ```
///
/// ESI は 0x6003 から周ごとに 0x1000 減り、4 周目に B の NOP (B+3) を指して INC EAX にする。それまでの
/// 周の書き込みはデータの頁へ行くので、4 周目の B はつないで移ったブロックである。
#[test]
fn a_chained_block_that_rewrites_itself_runs_the_new_instruction() {
    let (l, b) = (CODE + 0x10, CODE + 0x1000);
    let (mut ram, mut cpu) = program(&[0xB9, 5, 0, 0, 0]);
    put(&mut ram, CODE + 5, &jmp(CODE + 5, l));
    put(&mut ram, l, &[0x81, 0xEE, 0x00, 0x10, 0x00, 0x00, 0x49, 0x74, 0x05]);
    put(&mut ram, l.wrapping_add(9), &jmp(l.wrapping_add(9), b));
    put(&mut ram, l.wrapping_add(14), &[0xF4]);
    put(&mut ram, b, &[0xC6, 0x06, 0x40, 0x90]);
    put(&mut ram, b.wrapping_add(4), &jmp(b.wrapping_add(4), l));
    cpu.set_reg(Reg::Esi, b.wrapping_add(3 + 0x4000));
    let mut translator = jit(Limits::DEFAULT);
    for budget in 0..=40 {
        same_for(&mut translator, &ram, cpu, None, budget);
    }
    let (ran, after) = same_for(&mut translator, &ram, cpu, None, 1000);
    assert_eq!((ran.exit, after.reg(Reg::Eax)), (Exit::Trap(Trap::Privileged), 1));
}

/// module の import (module の名前, 名前, 表か)。
fn imports(wasm: &[u8]) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        let wasmparser::Payload::ImportSection(reader) = payload.unwrap() else { continue };
        for import in reader.into_imports() {
            let import = import.unwrap();
            out.push((import.module.to_owned(), import.name.to_owned(), matches!(import.ty, wasmparser::TypeRef::Table(_))));
        }
    }
    out
}

/// 表 (つなぎの表と、呼び口のブロックの表) を import するのはつなぎの module だけで、baseline と最適化の段のブロックは表を import せず
/// `env.chain` を import する (V8 は表を import する Instance ごとに表の大きさの分の仕事をし、表を import
/// した Instance が多いほど `Table.set` も重くなる)。
#[test]
fn only_the_chain_module_imports_the_link_table() {
    let (mut ram, _) = program(&calls_and_returns());
    let baseline = sake_wasm::translate::translate(&mut ram, CODE, None, sake_wasm::TargetProfile::BASELINE, &sake_wasm::head::Head::new(sake_wasm::head::Imports::All)).unwrap().wasm;
    let lifted = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, CODE + 10, None, BlockLimit::MAX));
    let optimized = sake_wasm::tier::module(&sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory), &lifted).unwrap();
    for wasm in [&baseline, &optimized] {
        let imports = imports(wasm);
        assert!(imports.iter().all(|(_, _, table)| !table), "{imports:?}");
        assert!(imports.iter().any(|(module, name, _)| module == "env" && name == sake_wasm::chain::EXPORT), "{imports:?}");
    }
    let chain = imports(&sake_wasm::chain::module());
    let tables: Vec<&str> = chain.iter().filter(|(_, _, table)| *table).map(|(_, name, _)| name.as_str()).collect();
    assert_eq!(tables, ["links", "blocks"], "{chain:?}");
    wasmparser::Validator::new().validate_all(&sake_wasm::chain::module()).unwrap();
}


/// 初めて入る番地で置き場に無い (翻訳していない) と分かっても、つないだブロックのつなぎは外さない
/// (書き換えで古くなったブロックを捨てるときだけ外す)。一度の実行の中で、どのブロックも一度しかつながない。
#[test]
fn a_miss_at_a_new_address_keeps_the_links() {
    const STUBS: u32 = 200;
    let (ram, cpu, _, budget) = super::harness::stub_loop(STUBS);
    let mut translator = super::harness::direct();
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = sake_cpu::exec::run(&mut expected_cpu, &mut expected_ram, None, budget);
    let (mut got_cpu, mut got_ram) = (cpu, ram);
    let mut links = Links::default();
    let got = translator.run_metered(&mut got_cpu, &mut got_ram, None, budget, &mut links).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    let blocks = u64::try_from(translator.blocks()).unwrap();
    assert!(blocks > u64::from(STUBS), "置いたブロック {blocks}");
    assert!(links.0 <= blocks, "つないだ回数 {} が置いたブロック {blocks} より多い (初めての番地でつなぎを外している)", links.0);
}

/// 熱くなったブロックを最適化の段で作り直しても、他のブロックのつなぎは外さない: 一つめの繰り返しをつないだ後、
/// 二つめの繰り返しのブロックを作り直してから一つめをもう一度回しても、つなぎ直さない。
#[test]
fn a_block_rebuilt_for_a_new_tier_keeps_other_links() {
    const BLOCKS: u32 = 8;
    let blocks = |at: u32| -> Vec<u32> { (0..BLOCKS).map(|index| at + index * 16).collect() };
    let later = CODE + 0x10;
    let (mut ram, cpu) = program(&[0xF4]);
    put_loop(&mut ram, CODE, &blocks(CODE + 0x40), 16);
    put_loop(&mut ram, later, &blocks(CODE + 0x200), 16);
    let profile = TargetProfile { tiering: sake_wasm::Tiering::After(4), regions: Regions::Single, translate_after: 0, batch_after: 0, ..TargetProfile::BASELINE };
    let mut translator = Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
    let mut links = [0; 3];
    for (entry, links) in [CODE, later, CODE].into_iter().zip(&mut links) {
        let mut got = cpu;
        got.eip = entry;
        let mut counted = Links::default();
        assert_eq!(translator.run_metered(&mut got, &mut ram, None, 10_000, &mut counted).unwrap().exit, Exit::Trap(Trap::Privileged));
        assert_eq!(got.reg(Reg::Ecx), 0);
        *links = counted.0;
    }
    let blocks = u64::from(BLOCKS);
    assert!(links[0] >= blocks && links[1] >= blocks, "作り直したブロックをつないでいない: {links:?}");
    assert!(links[2] <= 1, "一つめの繰り返しをつなぎ直している: {links:?}");
}

/// 置き場が上限に届いたら、余りができるまでまとめて追い出し、つなぎを全て外すのを稀にする: 毎回新しい番地へ
/// 飛ぶループで、追い出す回数はブロックの上限の 1/16 ごとに一度ほど。
#[test]
fn a_full_cache_rarely_drops_the_links() {
    const STUBS: u32 = 400;
    let (mut ram, cpu, _, budget) = super::harness::stub_loop(STUBS);
    let profile = TargetProfile { translate_after: 0, regions: Regions::Single, ..TargetProfile::OPTIMIZING };
    let mut translator = Translator::new(Wasmi::new().unwrap(), profile, Limits { blocks: 64, ..Limits::DEFAULT });
    let mut got = cpu;
    translator.run(&mut got, &mut ram, None, budget).unwrap();
    let flushes = translator.stats().flushes;
    assert!(flushes > 0, "上限に届いていない");
    assert!(flushes <= u64::from(STUBS) / 4, "読み込むたびに追い出している: {flushes} 回 (stub {STUBS})");
}
