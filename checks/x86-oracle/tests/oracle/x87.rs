//! x87 の命令の差分試験: 参照実行器と実 CPU で同じ x87 の状態から一つの命令を実行し、命令の後の
//! 制御語・状態語・タグ語・8 つのレジスタ (空きの中身も)・EFLAGS・汎用レジスタ・メモリを比べる。
//!
//! 実 CPU では、命令の前に FRSTOR で状態を入れ、命令の後に FNSAVE で取り出す (64 ビットのモードでも、
//! REX.W の無い形は 32 ビットの保護モードの 108 バイトの形)。最後の命令のアドレス (FIP) は、実 CPU の
//! アドレスが参照実行器のものと違うので比べない。
//!
//! FOP・FDP (と FCS・FDS) は CPU の型で振る舞いが違う。新しい Intel の CPU (参照実行器が倣う形) は
//! 隠していない例外のときだけ書き、ほかの CPU は x87 の命令のたびに書く。初めに一度だけ実 CPU を
//! 調べ (FOP を 0 にして FLD1 を実行し、FOP が変わるか)、命令のたびに書く CPU ではこの欄を比べない。
//!
//! 初めに待つ例外は無い。隠していない例外の試験では、制御語の隠すビットを無作為にして、命令が起こした
//! 隠していない例外の振る舞いを比べる。FLDCW・FLDENV は無作為な値を読むので、命令の後に隠していない
//! 例外が待つ状態にもなる (FNSAVE は待たない)。

use proptest::prelude::*;
use sake_cpu::decode::{DecodeError, decode};
use sake_cpu::exec::step;
use sake_cpu::f80::F80;
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::Op;
use sake_cpu::inst::x87::{Layout, X87};
use sake_cpu::{Flags, Reg};
use x86_oracle::x87::{comparable_status, differs_between_cpus, transcendental, within_an_ulp};
use x86_oracle::{Native, PAGE, State, in_child};

use super::image::{IMAGE, around_image, state_regs};
use super::{CODE, Rng, reference, scratch_memory};
mod cases;
use cases::{value, instruction, d9_instruction, exception_masks};
mod images;
use images::{IMAGE_BYTES, image, same_registers, register_images_agree, updates_last_instruction};
pub(super) use images::raises_sigill;

fn check(seed: u64, native: &mut Native, pick: fn(&mut Rng) -> (Vec<u8>, X87), unmask: bool) -> Result<(), TestCaseError> {
    // 実 CPU を調べるのは、この場合の scratch を置く前に。
    let updates = updates_last_instruction(native);
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let (bytes, op) = pick(&mut rng);
    let scratch_at = native.scratch_addr();
    let ebx = scratch_at + (PAGE as u32) / 2;
    let (regs, flags) = state_regs(&mut rng, ebx);

    // x87 の状態: 例外は全て隠し (`unmask` なら隠すかは例外ごとに無作為)、PC・RC・IC と、例外のフラグ・
    // 条件の符号・TOP・空きは無作為。立てておく例外のフラグは隠したものだけ (初めに待つ例外は無い)。
    let mut fpu = Fpu::INIT;
    let masks = exception_masks(&mut rng, unmask);
    fpu.set_control(masks | (rng.below(0x80) as u16) << 8);
    fpu.set_status(rng.next() as u16 & (0x7F40 | masks));
    for i in 0..8 {
        fpu.set_st(i, value(&mut rng));
    }
    let mut tags = 0u16;
    for at in 0..8 {
        if rng.below(3) == 0 {
            tags |= 3 << (at * 2);
        }
    }
    fpu.set_tags(tags);
    fpu.last_opcode = rng.below(0x800) as u16;
    fpu.last_data = rng.next() as u32;

    let mut memory = scratch_memory(&mut rng);
    // メモリのオペランドの浮動小数点数も、寄せた値にする。
    for at in (PAGE / 2 - 64..PAGE / 2 + 64).step_by(16) {
        if rng.chance() {
            memory[at..at + 10].copy_from_slice(&value(&mut rng).to_bytes());
        }
    }
    let image_at = (PAGE / 2).wrapping_add_signed(IMAGE as isize);
    memory[image_at..image_at + IMAGE_BYTES].copy_from_slice(&image(&fpu));

    // 参照実行器。
    let (mut cpu, mut model) = reference(&bytes, regs, flags, &memory, scratch_at);
    cpu.fpu = fpu;
    match step(&mut cpu, &mut model) {
        Ok(_) => {}
        Err(exit) => return Err(TestCaseError::fail(format!("{bytes:02x?} {op:?}: {exit:?}"))),
    }

    // 実 CPU: FRSTOR [ebx + IMAGE]、命令、FNSAVE [ebx + IMAGE]。
    let program = around_image(&[0xDD, 0xA3], &bytes, &[0xDD, 0xB3]);
    native.scratch().copy_from_slice(&memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 命令は x87 の命令一つで、メモリのオペランドは EBX ± 128 (scratch のページの中) だけ。
    // 初めに待つ例外は無く、命令が起こした隠していない例外も FNSAVE は待たない (#MF を起こさず、FPU を
    // 初期化して戻る)。分岐もしない。
    unsafe { native.run(&program, &mut state) };

    let saved = native.scratch()[image_at..image_at + IMAGE_BYTES].to_vec();
    if differs_between_cpus(op, &fpu) {
        return Ok(());
    }
    let got = image(&cpu.fpu);
    let operand = &memory[(PAGE / 2).wrapping_add_signed(isize::from(bytes[bytes.len() - 1].cast_signed()))..][..10];
    let what = format!("{bytes:02x?} {op:?} (オペランド {operand:02x?} 入力 {:02x?}、実 CPU {saved:02x?}、参照 {got:02x?})", image(&fpu));
    let word = |image: &[u8], at: usize| u16::from_le_bytes([image[at], image[at + 1]]);
    prop_assert_eq!(format!("{:#06x}", word(&got, 0)), format!("{:#06x}", word(&saved, 0)), "制御語 {}", what);
    prop_assert_eq!(format!("{:#06x}", comparable_status(op, word(&got, 4))), format!("{:#06x}", comparable_status(op, word(&saved, 4))), "状態語 {}", what);
    let tag_mask = same_registers(&got, &saved);
    prop_assert_eq!(format!("{:#06x}", word(&got, 8) & tag_mask), format!("{:#06x}", word(&saved, 8) & tag_mask), "タグ語 {}", what);
    prop_assert_eq!(&got[..4], &saved[..4], "環境 {}", what);
    // タグ語 (8..10) は上で比べた。
    prop_assert_eq!(&got[6..8], &saved[6..8], "環境 {}", what);
    prop_assert_eq!(&got[10..12], &saved[10..12], "環境 {}", what);
    if !updates {
        prop_assert_eq!(&got[16..28], &saved[16..28], "FOP・FDP {}", what);
    }
    prop_assert!(register_images_agree(op, &got[28..], &saved[28..]), "レジスタ {}", what);
    for (reg, expected) in Reg::ALL.into_iter().zip(state.regs) {
        if reg != Reg::Esp {
            prop_assert_eq!(cpu.reg(reg), expected, "{:?} {}", reg, what);
        }
    }
    prop_assert_eq!(cpu.flags.bits() & Flags::STATUS, state.flags as u32 & Flags::STATUS, "フラグ {}", what);
    // 環境を書く命令の FIP は比べない (実 CPU の命令のアドレス)。
    let mut expected_memory = native.scratch().to_vec();
    expected_memory[image_at..image_at + IMAGE_BYTES].copy_from_slice(&memory[image_at..image_at + IMAGE_BYTES]);
    // FIP の場所 (32 ビットの形は 12 から、16 ビットの形は 6 から) と、FOP・FDP を命令のたびに書く CPU では
    // その後の FCS から FDS まで。
    let fields = match op {
        X87::StoreEnv(_, Layout::Bits32) | X87::Save(_, Layout::Bits32) => Some((12, 16, 28)),
        X87::StoreEnv(_, Layout::Bits16) | X87::Save(_, Layout::Bits16) => Some((6, 8, 14)),
        _ => None,
    };
    if let Some((ip, ip_end, env_end)) = fields {
        let at = (PAGE / 2).wrapping_add_signed(isize::from(bytes[bytes.len() - 1].cast_signed()));
        let end = if updates { at + env_end } else { at + ip_end };
        expected_memory[at + ip..end].copy_from_slice(&model.scratch[at + ip..end]);
    }
    prop_assert!(model.scratch == expected_memory, "メモリ {}", what);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100_000, ..ProptestConfig::default() })]

    #[test]
    fn x87_instructions_match_the_real_cpu(seed in any::<u64>()) {
        thread_local! {
            static NATIVE: std::cell::RefCell<Native> = std::cell::RefCell::new(Native::new());
        }
        NATIVE.with(|native| check(seed, &mut native.borrow_mut(), instruction, false))?;
    }

    #[test]
    fn d9_register_instructions_match_the_real_cpu(seed in any::<u64>()) {
        thread_local! {
            static NATIVE: std::cell::RefCell<Native> = std::cell::RefCell::new(Native::new());
        }
        NATIVE.with(|native| check(seed, &mut native.borrow_mut(), d9_instruction, false))?;
    }

    /// 隠していない例外: 命令の後の状態語 (ES・B)・FOP・FDP と、行き先を書くかが実機と同じか。
    #[test]
    fn x87_unmasked_exceptions_match_the_real_cpu(seed in any::<u64>()) {
        thread_local! {
            static NATIVE: std::cell::RefCell<Native> = std::cell::RefCell::new(Native::new());
        }
        let pick = if seed % 4 == 0 { d9_instruction } else { instruction };
        NATIVE.with(|native| check(seed, &mut native.borrow_mut(), pick, true))?;
    }
}

/// FPREM と FPREM1 は最後のビットも C1 も比べる。超越関数だけ一つ分の差を許す。
#[test]
fn remainder_comparisons_are_exact() {
    use sake_cpu::f80::{Function, Math};

    let one = F80 { significand: 1 << 63, sign_exponent: 0x3FFF };
    let first = one.to_bytes();
    let adjacent = F80 { significand: one.significand | 1, ..one }.to_bytes();
    let farther = F80 { significand: one.significand | 2, ..one }.to_bytes();
    for nearest in [false, true] {
        let op = X87::Remainder { nearest };
        assert!(register_images_agree(op, &first, &first));
        assert!(!register_images_agree(op, &first, &adjacent), "{op:?}");
        assert_ne!(comparable_status(op, 0), comparable_status(op, 0x0200), "{op:?}");
    }
    for op in [X87::Trig(Function::Sin), X87::Math(Math::Log2)] {
        assert!(register_images_agree(op, &first, &adjacent), "{op:?}");
        assert!(!register_images_agree(op, &first, &farther), "{op:?}");
        assert_eq!(comparable_status(op, 0), comparable_status(op, 0x0200), "{op:?}");
        assert_ne!(comparable_status(op, 0), comparable_status(op, 0x4000), "{op:?}");
    }
}

/// 環境と状態の出し入れの各命令を、32 ビットと 0x66 付きの 16 ビットの両方で選ぶ。
#[test]
fn the_picks_cover_both_environment_layouts() {
    let mut layouts = [[false; 2]; 4];
    for seed in 0..20_000 {
        let mut rng = Rng(sake_harness::Rng::new(seed));
        let (bytes, op) = instruction(&mut rng);
        let (form, opcode, extension, layout) = match op {
            X87::StoreEnv(_, layout) => (0, 0xD9, 6, layout),
            X87::LoadEnv(_, layout) => (1, 0xD9, 4, layout),
            X87::Save(_, layout) => (2, 0xDD, 6, layout),
            X87::Restore(_, layout) => (3, 0xDD, 4, layout),
            _ => continue,
        };
        let unprefixed = bytes.strip_prefix(&[0x66]);
        assert_eq!(unprefixed.is_some(), layout == Layout::Bits16, "{op:?}: {bytes:02x?}");
        let [actual_opcode, modrm, ..] = unprefixed.unwrap_or(bytes.as_slice()) else {
            panic!("{op:?}: {bytes:02x?}");
        };
        assert_eq!((*actual_opcode, (*modrm >> 3) & 7), (opcode, extension), "{op:?}: {bytes:02x?}");
        assert_ne!(*modrm & 0xC0, 0xC0, "{op:?}: {bytes:02x?}");
        let index = match layout {
            Layout::Bits32 => 0,
            Layout::Bits16 => 1,
            Layout::Real32 | Layout::Real16 => panic!("平らな読み取りが実モードの形を返した: {op:?}: {bytes:02x?}"),
        };
        layouts[form][index] = true;
    }
    assert_eq!(layouts, [[true; 2]; 4], "FNSTENV, FLDENV, FNSAVE, FRSTOR (32/16)");
}

/// 隠していない例外の試験は例外を隠さない場合も選び、隠す試験は全て隠す。
#[test]
fn unmasked_runs_leave_some_exceptions_unmasked() {
    let mut rng = Rng(sake_harness::Rng::new(1));
    assert!((0..64).any(|_| exception_masks(&mut rng, true) != 0x3F));
    assert!((0..64).all(|_| exception_masks(&mut rng, false) == 0x3F));
}

/// 予約の番号 (Intel SDM が定めない D8 から DF の形) は、実機でも定義されていない命令 (#UD、SIGILL) になる。
/// 全てのレジスタの形と、reg の欄ごとのメモリの形 (`[ebx + disp8]`) を、0x66 の有る無しで一つずつ別のプロセスで
/// 実行し、参照実行器の解読が Invalid になることと実機が SIGILL で止まることが一致するか確かめる。
#[test]
fn reserved_x87_encodings_raise_invalid_opcode_on_the_real_cpu() {
    let mut native = Native::new();
    let ebx = native.scratch_addr() + (PAGE as u32) / 2;
    let mut mismatches = Vec::new();
    for prefixed in [false, true] {
        for opcode in 0xD8u8..=0xDF {
            for modrm in (0u8..=0xFF).filter(|modrm| *modrm >= 0xC0 || *modrm & 0xC7 == 0x43) {
                let mut bytes = if prefixed { vec![0x66] } else { Vec::new() };
                bytes.extend_from_slice(&[opcode, modrm]);
                if modrm < 0xC0 {
                    bytes.push(0);
                }
                let invalid = matches!(decode(&bytes, CODE), Err(DecodeError::Invalid));
                let illegal = raises_sigill(&mut native, &bytes, ebx);
                if invalid != illegal {
                    mismatches.push(format!("{bytes:02x?}: 参照 {invalid}、実 CPU {illegal}"));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "#UD が実機と違う: {mismatches:?}");
}

