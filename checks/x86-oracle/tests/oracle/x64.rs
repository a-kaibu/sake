//! 64 ビットの参照実行器 (sake-x64) と実 CPU の差分試験。

use x86_oracle::PAGE;
use x86_oracle::traced::{CODE, State, Stop, Traced};
use x86_oracle::x64::{Peer, agree, agree_avx, agree_bits, agree_far, agree_strings, beyond_48_bits, vendor};

/// 子は、親が低い番地に作った頁を引き継がない (引き継ぐと、無いはずの番地への読み書きが成功する)。
#[test]
fn the_child_does_not_inherit_low_pages() {
    // SAFETY: 新しい無名のマッピングを求めるだけで、既存のメモリには触れない。
    let page = unsafe { libc::mmap(std::ptr::null_mut(), PAGE, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_32BIT, -1, 0) };
    assert_ne!(page, libc::MAP_FAILED);
    let mut traced = Traced::new();
    // mov [rax], al
    traced.page(0)[..2].copy_from_slice(&[0x88, 0x00]);
    let mut state = State { regs: [0; 16], rip: CODE.at, flags: 0x202, mxcsr: 0x1F80, ..State::default() };
    state.regs[0] = page as u64;
    let stop = traced.step(&mut state);
    // SAFETY: 上で作った自分の頁で、誰も使っていない。
    unsafe { libc::munmap(page, PAGE) };
    assert_eq!(stop, Stop::Page(page as u64));
}

/// 子が自分のために持つメモリでは例外が起きないので、比べる側が見分けられるようにする。
#[test]
fn the_child_knows_its_own_memory() {
    let on_stack = 0u8;
    let mut traced = Traced::new();
    // mov al, [rax]
    traced.page(0)[..2].copy_from_slice(&[0x8A, 0x00]);
    for (at, own) in [(&raw const on_stack as u64, true), (Traced::new as fn() -> Traced as usize as u64, true), (0x1234_5678, false), (0x1000_0000_0000, false)] {
        let mut state = State { regs: [at; 16], rip: CODE.at, flags: 0x202, mxcsr: 0x1F80, ..State::default() };
        assert_eq!(traced.owns(at), own, "{at:#x}");
        assert_eq!(traced.step(&mut state), if own { Stop::Done } else { Stop::Page(at) }, "{at:#x}");
    }
}

/// 57 ビットの番地の CPU (5 段のページ表) かは、48 ビットで正準でない最初の番地に触れた例外で分かる。
#[test]
fn the_child_knows_how_wide_addresses_are() {
    let mut traced = Traced::new();
    let wide = traced.wide();
    // mov al, [rax]
    traced.page(0)[..2].copy_from_slice(&[0x8A, 0x00]);
    for (at, stop) in [(0x8000_0000_0000, if wide { Stop::Page(0x8000_0000_0000) } else { Stop::Protection }), (1 << 56, Stop::Protection)] {
        let mut state = State { regs: [at; 16], rip: CODE.at, flags: 0x202, mxcsr: 0x1F80, ..State::default() };
        assert_eq!(traced.step(&mut state), stop, "{at:#x}");
    }
}

/// 57 ビットの CPU との違いとして見逃すのは、48 ビットで正準でない番地のせいのものだけ。
#[test]
fn only_addresses_beyond_48_bits_excuse_a_different_stop() {
    let edge = 0x7FFF_FFFF_FFF9;
    for (want, got, rip, excused) in [
        (Stop::Protection, Stop::Page(0x8000_0000_0000), 0, true),
        (Stop::Stack, Stop::Page(0xFFFF_7FFF_FFFF_FFFC), 0, true),
        (Stop::Protection, Stop::Page(edge), 0, true),
        (Stop::Protection, Stop::Done, 0xFF17_2B83_8460_0027, true),
        (Stop::Stack, Stop::Protection, 0, true),
        (Stop::Protection, Stop::Page(0x6000_5000), 0, false),
        (Stop::Protection, Stop::Done, 0x5000_0000, false),
        (Stop::Protection, Stop::Stack, 0x8000_0000_0000, false),
        (Stop::Page(edge), Stop::Page(0x8000_0000_0000), 0, false),
        (Stop::Done, Stop::Page(0x8000_0000_0000), 0, false),
    ] {
        assert_eq!(beyond_48_bits(want, got, rip), excused, "{want:?} {got:?} {rip:#x}");
    }
}

/// 無作為な命令を、試験を動かしている CPU と比べる。
#[test]
fn random_instructions_match_the_cpu() {
    agree(Traced::new, Peer::Cpu(vendor()));
}

/// 無作為な遠い分岐、呼び出し、復帰、IRET を、試験を動かしている CPU と比べる。
#[test]
fn random_far_transfers_match_the_cpu() {
    agree_far(Traced::new, Peer::Cpu(vendor()));
}

/// POPCNT・TZCNT・LZCNT と BMI1・BMI2 を、実 CPU と比べる。
#[test]
fn random_bit_instructions_match_the_cpu() {
    agree_bits(Traced::new, Peer::Cpu(vendor()));
}

/// SSE4.2 の文字列の比較を、実 CPU と比べる。
#[test]
fn random_string_comparisons_match_the_cpu() {
    agree_strings(Traced::new, Peer::Cpu(vendor()));
}

/// VEX の SIMD の命令 (移動、整数の演算、VZEROUPPER・VZEROALL) を、実 CPU と比べる。
#[test]
fn random_avx_instructions_match_the_cpu() {
    assert!(std::arch::is_x86_feature_detected!("avx2"), "AVX2 を持つ CPU で比べる");
    agree_avx(Traced::new, Peer::Cpu(vendor()));
}
