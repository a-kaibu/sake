//! FNSAVE の像の組み立てと比べ方、実 CPU の性質。

use super::*;

/// 像のバイト数。
pub(super) const IMAGE_BYTES: usize = 108;

/// 32 ビットの形の環境 (28 バイト) と、ST(0) から ST(7) の並びのレジスタの像。予約の上位 16 ビットは 1、
/// FCS・FDS は 0 (FIP は比べないので 0)。
pub(super) fn image(fpu: &Fpu) -> [u8; IMAGE_BYTES] {
    let mut out = [0u8; IMAGE_BYTES];
    for at in [2, 6, 10, 26] {
        out[at..at + 2].copy_from_slice(&[0xFF, 0xFF]);
    }
    out[0..2].copy_from_slice(&fpu.control().to_le_bytes());
    out[4..6].copy_from_slice(&fpu.status().to_le_bytes());
    out[8..10].copy_from_slice(&fpu.tags().to_le_bytes());
    out[18..20].copy_from_slice(&fpu.last_opcode.to_le_bytes());
    out[20..24].copy_from_slice(&fpu.last_data.to_le_bytes());
    for i in 0..8u8 {
        let at = 28 + usize::from(i) * 10;
        out[at..at + 10].copy_from_slice(&fpu.raw(i).to_bytes());
    }
    out
}

/// 二つの像でタグ語を比べるビット。値が一つ分ずれたレジスタ (超越関数だけ) は、タグも違いうる (非正規化数の
/// 最小の値が 0 になるなど) ので、そのレジスタの 2 ビットは比べない。タグ語は物理的なレジスタの順、像は ST(i) の順。
pub(super) fn same_registers(got: &[u8], saved: &[u8]) -> u16 {
    let top = u16::from_le_bytes([saved[4], saved[5]]) >> 11 & 7;
    let mut mask = 0xFFFFu16;
    for i in 0..8u16 {
        let at = 28 + usize::from(i) * 10;
        if got[at..at + 10] != saved[at..at + 10] {
            mask &= !(3 << (((top + i) & 7) * 2));
        }
    }
    mask
}

/// 超越関数以外のレジスタ像は全てのバイトを比べる。
pub(super) fn register_images_agree(op: X87, ours: &[u8], theirs: &[u8]) -> bool {
    if !transcendental(op) {
        return ours == theirs;
    }
    ours.len() == theirs.len() && ours.len().is_multiple_of(10)
        && ours.as_chunks::<10>().0.iter().zip(theirs.as_chunks::<10>().0).all(|(a, b)| within_an_ulp(a, b))
}

/// 実 CPU が FOP を x87 の命令のたびに書くか (一度だけ調べる)。
pub(super) fn updates_last_instruction(native: &mut Native) -> bool {
    thread_local! {
        static UPDATES: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }
    if let Some(updates) = UPDATES.get() {
        return updates;
    }
    let image_at = (PAGE / 2).wrapping_add_signed(IMAGE as isize);
    let mut memory = vec![0u8; PAGE];
    memory[image_at..image_at + IMAGE_BYTES].copy_from_slice(&image(&Fpu::INIT));
    // FRSTOR [ebx + IMAGE]、FLD1、FNSAVE [ebx + IMAGE]。
    let mut program = vec![0xDD, 0xA3];
    program.extend_from_slice(&IMAGE.to_le_bytes());
    program.extend_from_slice(&[0xD9, 0xE8, 0xDD, 0xB3]);
    program.extend_from_slice(&IMAGE.to_le_bytes());
    native.scratch().copy_from_slice(&memory);
    let mut regs = [0u32; 8];
    regs[3] = native.scratch_addr() + (PAGE as u32) / 2;
    let mut state = State { regs, flags: 2 };
    // SAFETY: FLD1 は例外を起こさず、メモリは scratch のページの中の像だけ。
    unsafe { native.run(&program, &mut state) };
    let saved = &native.scratch()[image_at..image_at + IMAGE_BYTES];
    let updates = u16::from_le_bytes([saved[18], saved[19]]) != 0;
    if updates {
        eprintln!("この CPU は FOP・FDP を x87 の命令のたびに書く。FOP・FDP・FCS・FDS は比べない");
    }
    UPDATES.set(Some(updates));
    updates
}

/// 命令 `bytes` を別のプロセスで実行し、SIGILL で止まったか。
pub(crate) fn raises_sigill(native: &mut Native, bytes: &[u8], ebx: u32) -> bool {
    // 例外は全て隠した初めの状態 (FNINIT) で、メモリのオペランドは scratch の中。
    let mut program = vec![0xDB, 0xE3];
    program.extend_from_slice(bytes);
    // SAFETY: 子は命令を一つ実行して `_exit` か信号で終わるだけで、確保もロックもしない (命令列は親が組んだ)。
    let status = unsafe {
        in_child(|| {
            let mut regs = [0u32; 8];
            regs[3] = ebx;
            native.run(&program, &mut State { regs, flags: 2 });
            libc::_exit(0);
        })
    };
    libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGILL
}
