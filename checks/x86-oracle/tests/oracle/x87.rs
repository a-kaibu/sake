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
use x86_oracle::{Native, PAGE, State};

use super::{CODE, IMAGE, Rng, around_image, reference, scratch_memory, state_regs};

/// 像のバイト数。
const IMAGE_BYTES: usize = 108;

/// 比べる値に寄せた 80 ビットの値。
fn value(rng: &mut Rng) -> F80 {
    let sign = if rng.chance() { 0x8000u16 } else { 0 };
    let random = rng.next();
    let (exponent, significand) = match rng.below(14) {
        0 => (0, 0),
        1 => (0, random >> 1 >> rng.below(63)),
        2 => (0, (1 << 63) | (random >> 1)),
        3 => (0x7FFF, 1 << 63),
        4 => (0x7FFF, (3 << 62) | (random >> 2)),
        5 => (0x7FFF, (1 << 63) | ((random >> 2) | 1)),
        6 => (0x7FFF, 0xC000_0000_0000_0000),
        7 => (rng.below(0x7FFF) as u16, random >> 1),
        8 => (0x3FFF + rng.below(64) as u16, (1 << 63) | (random >> rng.below(64))),
        9 => (0x3FFF + rng.below(64) as u16, 1 << 63 | (random & !0xFFFF)),
        10 => (1 + rng.below(80) as u16, (1 << 63) | random),
        11 => (0x7FFE - rng.below(80) as u16, (1 << 63) | random),
        12 => (0x3FFF - rng.below(80) as u16, (1 << 63) | (random & 0xFFFF_FF00_0000_0000)),
        _ => (rng.below(0x8000) as u16, (1 << 63) | random),
    };
    F80 { significand, sign_exponent: sign | (exponent & 0x7FFF) }
}

/// 解読でき、参照実行器が扱う x87 の命令。メモリの形は `[ebx + disp8]`。
fn instruction(rng: &mut Rng) -> (Vec<u8>, X87) {
    loop {
        let opcode = 0xD8 + rng.below(8) as u8;
        let reg = rng.below(8) as u8;
        let mut bytes = vec![opcode];
        if rng.below(3) == 0 {
            // 環境と状態の出し入れ (D9 /4・/6、DD /4・/6) は 0x66 つきの 16 ビットの形も選ぶ。
            if matches!((opcode, reg), (0xD9 | 0xDD, 4 | 6)) && rng.chance() {
                bytes.insert(0, 0x66);
            }
            bytes.push(0x43 | (reg << 3));
            bytes.push((rng.below(96).cast_signed() - 48) as u8);
        } else {
            bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
        }
        match decode(&bytes, CODE) {
            Ok(inst) if usize::from(inst.len) == bytes.len() => {
                if let Op::X87(op) = inst.op {
                    return (bytes, op);
                }
            }
            Ok(_) | Err(DecodeError::Unsupported | DecodeError::Invalid) => {}
            Err(other) => panic!("{bytes:02x?}: {other:?}"),
        }
    }
}

/// 32 ビットの形の環境 (28 バイト) と、ST(0) から ST(7) の並びのレジスタの像。予約の上位 16 ビットは 1、
/// FCS・FDS は 0 (FIP は比べないので 0)。
fn image(fpu: &Fpu) -> [u8; IMAGE_BYTES] {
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

/// D9 の、ModRM が E0 から FF の命令 (ST(0) と ST(1) の演算、定数、超越関数、指数と剰余)。全ての x87 の命令から
/// 選ぶと一つの命令が出る割合は 1/800 ほどで、値の境目を確かめるには少ないので、ここだけを別に選ぶ。
fn d9_instruction(rng: &mut Rng) -> (Vec<u8>, X87) {
    loop {
        let bytes = vec![0xD9, 0xE0 + rng.below(0x20) as u8];
        match decode(&bytes, CODE) {
            Ok(inst) => {
                if let Op::X87(op) = inst.op {
                    return (bytes, op);
                }
            }
            Err(DecodeError::Unsupported | DecodeError::Invalid) => {}
            Err(other) => panic!("{bytes:02x?}: {other:?}"),
        }
    }
}

/// 実機の値が正しく丸めた値と最後のビットの一つ分ずれうる命令 (三角関数と超越関数)。差を許すのはこれだけで、
/// 剰余・指数・算術などの厳密な命令は全てのビットを比べる。全ての命令を一つずつ挙げる (命令を足すと、
/// どちらかに決めるまでビルドが通らない)。
fn transcendental(op: X87) -> bool {
    match op {
        X87::Trig(_) | X87::Math(_) => true,
        X87::Load(_)
        | X87::Constant(_)
        | X87::Store { .. }
        | X87::StorePopQuiet(_)
        | X87::Arith { .. }
        | X87::ArithTo { .. }
        | X87::Compare { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Examine
        | X87::Unary(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::Exchange(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Wait
        | X87::Nop
        | X87::Legacy => false,
    }
}

/// 例外の隠し方 (制御語の下位 6 ビット)。`unmask` なら例外ごとに無作為、でなければ全て隠す。
fn exception_masks(rng: &mut Rng, unmask: bool) -> u16 {
    if unmask { rng.below(0x40) as u16 } else { 0x3F }
}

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

/// 非正規化数を値はそのままに返す二つの場合 (∞ で割る FPREM・FPREM1 の余り、±0 でずらす FSCALE) で下位桁
/// あふれを隠していないときは CPU で違う: Xeon (Intel、参照実行器が倣う形) は下位桁あふれにせず、CI の機械の
/// CPU は下位桁あふれにして指数をずらした値を書く。この場合だけは比べない。
fn differs_between_cpus(op: X87, fpu: &Fpu) -> bool {
    let denormal = |x: F80| x.sign_exponent.trailing_zeros() >= 15 && x.significand != 0 && x.significand >> 63 == 0;
    let infinite = |y: F80| y.sign_exponent & 0x7FFF == 0x7FFF && y.significand == 1 << 63;
    let zero = |y: F80| y.sign_exponent.trailing_zeros() >= 15 && y.significand == 0;
    let by = match op {
        X87::Remainder { .. } => fpu.st(1).is_some_and(infinite),
        X87::Scale => fpu.st(1).is_some_and(zero),
        _ => false,
    };
    by && fpu.control() & 0x10 == 0 && fpu.st(0).is_some_and(denormal)
}

/// 二つの像でタグ語を比べるビット。値が一つ分ずれたレジスタ (超越関数だけ) は、タグも違いうる (非正規化数の
/// 最小の値が 0 になるなど) ので、そのレジスタの 2 ビットは比べない。タグ語は物理的なレジスタの順、像は ST(i) の順。
fn same_registers(got: &[u8], saved: &[u8]) -> u16 {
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

/// 実機の最後のビットの一つ分の差が C1 に出ることがあるのは超越関数だけ。
fn comparable_status(op: X87, status: u16) -> u16 {
    if transcendental(op) { status & !0x0200 } else { status }
}

/// 超越関数以外のレジスタ像は全てのバイトを比べる。
fn register_images_agree(op: X87, ours: &[u8], theirs: &[u8]) -> bool {
    if !transcendental(op) {
        return ours == theirs;
    }
    ours.len() == theirs.len() && ours.len().is_multiple_of(10)
        && ours.as_chunks::<10>().0.iter().zip(theirs.as_chunks::<10>().0).all(|(a, b)| within_an_ulp(a, b))
}

/// 二つの 80 ビットの値 (10 バイト) が等しいか、同じ符号で隣り合う (正規化した数か非正規化数で最後のビットの一つ分)。
/// 非正規化数の三角関数は CPU で違う: Xeon (Intel) は丸めの方向によらず x と 1 を返し、CI の機械は丸めの方向に
/// 従って最後のビットを一つ動かす (sin は 0 の側、cos は 1 の下)。sake は前者に合わせる。
fn within_an_ulp(a: &[u8], b: &[u8]) -> bool {
    let key = |bytes: &[u8]| {
        let significand = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let sign_exponent = u16::from_le_bytes([bytes[8], bytes[9]]);
        // 正規化した数 (整数のビットが立つ) と非正規化数 (指数 0) は、指数と仮数の小数部をつないだ値で並ぶ。
        let ordered = significand >> 63 == 1 || sign_exponent.trailing_zeros() >= 15;
        (sign_exponent >> 15, (i128::from(sign_exponent & 0x7FFF) << 63) + i128::from(significand & !(1 << 63)), ordered)
    };
    let ((sign_a, order_a, ordered_a), (sign_b, order_b, ordered_b)) = (key(a), key(b));
    a == b || (sign_a == sign_b && ordered_a && ordered_b && (order_a - order_b).abs() == 1)
}

/// 実 CPU が FOP を x87 の命令のたびに書くか (一度だけ調べる)。
fn updates_last_instruction(native: &mut Native) -> bool {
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

/// 命令 `bytes` を別のプロセスで実行し、SIGILL で止まったか。
pub(super) fn raises_sigill(native: &mut Native, bytes: &[u8], ebx: u32) -> bool {
    // 例外は全て隠した初めの状態 (FNINIT) で、メモリのオペランドは scratch の中。
    let mut program = vec![0xDB, 0xE3];
    program.extend_from_slice(bytes);
    // SAFETY: 子のプロセスは命令を一つ実行して終わるだけで、親の状態に触れない。
    unsafe {
        let child = libc::fork();
        assert!(child >= 0, "fork できない");
        if child == 0 {
            let mut regs = [0u32; 8];
            regs[3] = ebx;
            native.run(&program, &mut State { regs, flags: 2 });
            libc::_exit(0);
        }
        let mut status = 0;
        libc::waitpid(child, &raw mut status, 0);
        libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGILL
    }
}
