//! 64 ビットの参照実行器 (sake-x64) と実 CPU の差分試験。

use x86_oracle::PAGE;
use x86_oracle::traced::{CODE, State, Stop, Traced};
use x86_oracle::x64::{Peer, agree, vendor};

/// 子は、親が低い番地に作った頁を引き継がない (引き継ぐと、無いはずの番地への読み書きが成功する)。
#[test]
fn the_child_does_not_inherit_low_pages() {
    // SAFETY: 新しい無名のマッピングを求めるだけで、既存のメモリには触れない。
    let page = unsafe { libc::mmap(std::ptr::null_mut(), PAGE, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_32BIT, -1, 0) };
    assert_ne!(page, libc::MAP_FAILED);
    let mut traced = Traced::new();
    // mov [rax], al
    traced.page(0)[..2].copy_from_slice(&[0x88, 0x00]);
    let mut state = State { regs: [0; 16], rip: CODE.at, flags: 0x202, fs_base: 0, gs_base: 0, xmm: [0; 16], mxcsr: 0x1F80 };
    state.regs[0] = page as u64;
    let stop = traced.step(&mut state);
    // SAFETY: 上で作った自分の頁で、誰も使っていない。
    unsafe { libc::munmap(page, PAGE) };
    assert_eq!(stop, Stop::Page(page as u64));
}

/// 無作為な命令を、試験を動かしている CPU と比べる。
#[test]
fn random_instructions_match_the_cpu() {
    agree(Traced::new, Peer::Cpu(vendor()));
}
