//! ps_1_1 の列の決まりの試験。

use super::{END, Instruction, PIXEL_1_1, Pixel11};

/// 版の語から終わりの語までの列 `words` が決まりに合うか。
fn sound(words: &[u32]) -> bool {
    let Some((&PIXEL_1_1, mut rest)) = words.split_first() else { return false };
    let mut shader = Pixel11::default();
    while let Some((&head, after)) = rest.split_first() {
        if head == END {
            return after.is_empty() && shader.done();
        }
        let Some(instruction) = Instruction::from_word(head) else { return false };
        let count = crate::guest::host_len(instruction.operands());
        let mut operands = [0; 5];
        let Some((given, left)) = after.split_at_checked(count) else { return false };
        operands[..count].copy_from_slice(given);
        rest = left;
        let Some(next) = shader.after(instruction, operands) else { return false };
        shader = next;
    }
    false
}

/// tex t0。
const TEX: [u32; 2] = [0x42, 0xB00F_0000];
/// mov r0, t0。
const COPY: [u32; 3] = [1, 0x800F_0000, 0xB0E4_0000];

/// 体験版 e155 の三つの形は合い、一つずつ崩した列は合わない。
#[test]
fn only_sound_shaders_are_taken() {
    let of = |body: &[&[u32]]| sound(&[&[PIXEL_1_1], body.concat().as_slice(), &[END]].concat());
    let define = [0x51, 0xA00F_0000, 0xFFFF, 0, 0, 0];
    let gray = [8, 0x8007_0000, 0xB0E4_0000, 0xA0E4_0000];
    let alpha = [1, 0x8008_0000, 0xB0FF_0000];
    let share = [3, 0x800F_0001, 0xA0E4_0000, 0xB0E4_0000];
    let scale = [5, 0x800F_0000, 0xA0E4_0001, 0x80E4_0001];
    let sum = [2, 0x800F_0000, 0xB0E4_0000, 0x80E4_0000];
    assert!(of(&[&define, &TEX, &gray, &alpha]));
    assert!(of(&[&define, &TEX, &share, &scale, &sum, &alpha]));
    assert!(of(&[&TEX, &COPY]));
    let broken: [&[&[u32]]; 16] = [
        &[],                                              // 答えを書かない
        &[&define, &TEX, &gray],                          // アルファを書かない
        &[&COPY],                                         // 標本していない t0 を読む
        &[&TEX, &scale, &COPY],                           // 書いていない r1 を読む
        &[&TEX, &TEX, &COPY],                             // 同じ標本を二度
        &[&[0x42, 0xB00F_0001], &TEX, &COPY],             // 標本の順
        &[&TEX, &COPY, &[0x42, 0xB00F_0001]],             // 算術の後の標本
        &[&TEX, &define, &COPY],                          // 標本の後の def
        &[&[0x42, 0xB00F_0004], &COPY],                   // 無い t4
        &[&TEX, &[1, 0x800F_0002, 0xB0E4_0000], &COPY],   // 無い r2
        &[&TEX, &[1, 0x800F_0000, 0xA0E4_0008], &COPY],   // 無い c8
        &[&TEX, &[1, 0x801F_0000, 0xB0E4_0000], &COPY],   // 修飾した書く先
        &[&TEX, &[1, 0x800F_0000, 0xB1E4_0000], &COPY],   // 修飾した元
        &[&TEX, &[8, 0x8008_0000, 0xB0E4_0000, 0xB0E4_0000], &COPY], // アルファだけの dp3
        &[&TEX, &[0x4000_0001, 0x800F_0000, 0xB0E4_0000]], // 組にした命令
        &[&TEX, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY], // 九つの算術
    ];
    for (index, body) in broken.iter().enumerate() {
        assert!(!of(body), "崩した列 {index}");
    }
    assert!(!sound(&[&[0xFFFF_0104], TEX.as_slice(), &COPY, &[END]].concat()));
}
