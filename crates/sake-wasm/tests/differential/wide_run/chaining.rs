//! つなぎと書き換えの試験。

use sake_harness::wide::{CODE, DATA};
use sake_wasm::dispatch::Limits;
use sake_x64::exec::Exit;
use sake_x64::Reg;
use crate::wide_pair::jit;
use crate::wide_ram::WINDOW;
use super::{branch, calling_loop, program};

/// ブロックは互いにつながり、一度の呼び出しで周を続ける。表に載った頁へのアクセスは遅い経路へ来ない。
#[test]
pub(super) fn x64_blocks_chain_without_returning_to_the_host() {
    let mut pair = program(jit(0, Limits::DEFAULT), &calling_loop(), true);
    pair.cpu.set_reg(Reg::Rcx, 1000);
    let ran = pair.run("つなぎ", None, 100_000);
    assert_eq!((ran.steps, matches!(ran.exit, Exit::Trap(_))), (7000, true));
    let stats = pair.jit.stats();
    assert!(stats.calls < 20 && stats.links == 3 && pair.actual.slow < 20, "{stats:?} {}", pair.actual.slow);
    // つなぎは実行をまたいで残る。
    for _ in 0..3 {
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rcx, 100);
        pair.run("二度目", None, 100_000);
    }
    assert_eq!(pair.jit.stats().links, 3);
}

/// つないだブロックが、つないだ別のブロックの命令を (そのままの番地からも別名からも) 書き換えると、次に入るときは新しい命令を実行する。
#[test]
pub(super) fn x64_code_rewritten_by_a_linked_block_runs_anew() {
    for target in [CODE + 0x40, WINDOW + 0x40] {
        // 0: mov [rdi],cl; jmp 0x40    0x40: add rax,imm8 (0x43 が即値); dec rcx; jne 0; hlt
        let mut code = vec![0x88, 0x0F];
        branch(&mut code, None, 0x40);
        code.resize(0x40, 0xF4);
        code.extend([0x48, 0x83, 0xC0, 0x00, 0x48, 0xFF, 0xC9]);
        branch(&mut code, Some(5), 0);
        for fast in [false, true] {
            let mut pair = program(jit(1, Limits::DEFAULT), &code, fast);
            pair.cpu.set_reg(Reg::Rdi, target + 3);
            pair.cpu.set_reg(Reg::Rcx, 100);
            let ran = pair.run("書き換え", None, 10_000);
            assert_eq!(ran.steps, 500);
            assert_eq!(pair.cpu.reg(Reg::Rax), 5050);
            assert!(pair.jit.stats().invalidated > 50);
        }
    }
}

/// つないだ先のブロックが、入口のブロックとは別の頁にある自分の続きの命令を (別名からも) 書き換えたら、その周から新しい命令を実行する。
#[test]
pub(super) fn a_linked_x64_block_that_rewrites_itself_runs_the_new_code() {
    // 0: jmp 0x1040    0x1040: mov [rdi],cl; add rax,imm8 (0x1045 が即値); dec rcx; jne 0; hlt
    let mut code = Vec::new();
    branch(&mut code, None, 0x1040);
    code.resize(0x1040, 0xF4);
    code.extend([0x88, 0x0F, 0x48, 0x83, 0xC0, 0x00, 0x48, 0xFF, 0xC9]);
    branch(&mut code, Some(5), 0);
    code.push(0xF4);
    for target in [DATA + 0x45, WINDOW + 0x45] {
        let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
        pair.reference.remap(6, Some((1, true)));
        pair.actual.remap(6, Some((1, true)));
        // 一周目は別の頁へ書いて、二つのブロックをつなぐ。
        pair.cpu.set_reg(Reg::Rdi, DATA + 0x1000);
        pair.cpu.set_reg(Reg::Rcx, 2);
        pair.run("書き換えの前", None, 100);
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rdi, target);
        pair.cpu.set_reg(Reg::Rcx, 100);
        pair.run("書き換え", None, 10_000);
        assert_eq!(pair.cpu.reg(Reg::Rax), 5050);
    }
}

/// 見張った頁への書き込みでつなぎを外した後も、書かれていない頁のブロックはまたつながる。
#[test]
pub(super) fn x64_blocks_chain_again_after_a_write_to_a_watched_page() {
    // 0: jmp 0x1040    0x1040: jmp 0x40    0x40: mov [rdi],cl; mov rdi,rsi; jmp 0x60    0x60: dec rcx; jne 0x40; hlt
    let mut code = Vec::new();
    branch(&mut code, None, 0x1040);
    code.resize(0x40, 0xF4);
    code.extend([0x88, 0x0F, 0x48, 0x89, 0xF7]);
    branch(&mut code, None, 0x60);
    code.resize(0x60, 0xF4);
    code.extend([0x48, 0xFF, 0xC9]);
    branch(&mut code, Some(5), 0x40);
    code.resize(0x1040, 0xF4);
    branch(&mut code, None, 0x40);
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    // 一周だけ書いて全てのブロックをつなぎ、次の実行の一周目で、つないだブロック (0x1040) の頁を書く。
    for (to, rounds) in [(DATA + 0x1000, 3), (DATA + 0x100, 100)] {
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rsi, DATA + 0x1000);
        pair.cpu.set_reg(Reg::Rdi, to);
        pair.cpu.set_reg(Reg::Rcx, rounds);
        pair.run("見張った頁への書き込み", None, 10_000);
    }
    assert!(pair.jit.stats().calls < 20, "{:?}", pair.jit.stats());
}
