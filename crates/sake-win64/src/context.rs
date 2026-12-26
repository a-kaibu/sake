//! x64 の例外の配送が使う、CONTEXT (0x4D0 バイト) の像と、スタックの下に置く所の計算。
//!
//! 値を受けて値を返すだけで、ゲストのメモリもスレッドも知らない。

use sake_cpu::Flags;
use sake_cpu::sse::Mxcsr;
use sake_num::{Absent, OrAbsent as _};
use sake_x64::context::FX_BYTES;
use sake_x64::{Cpu, Reg};

/// CONTEXT のバイト数。
pub const CONTEXT: usize = 0x4D0;
/// [`CONTEXT`] の番地の幅の値。
const CONTEXT_BYTES: u64 = 0x4D0;
/// EXCEPTION_RECORD のバイト数。
pub const RECORD: u64 = 152;
/// EXCEPTION_POINTERS (番地二つ) のバイト数。
const POINTERS: u64 = 16;
/// 例外の配送が書く ContextFlags (CONTEXT_AMD64 の制御・整数・セグメント・浮動小数点・デバッグ・拡張の状態)。
const CONTEXT_FLAGS: u32 = 0x0010_005F;
/// ContextFlags の制御 (RIP・RSP・RFLAGS)・整数・浮動小数点の部分。
pub const CONTEXT_CONTROL: u32 = 0x0010_0001;
/// 整数の部分 (RSP を除く汎用レジスタ)。
pub const CONTEXT_INTEGER: u32 = 0x0010_0002;
/// 浮動小数点の部分 (FXSAVE の像と MXCSR)。
pub const CONTEXT_FLOATING_POINT: u32 = 0x0010_0008;
/// 欄の位置。
pub const FLAGS_AT: usize = 0x30;
const MXCSR_AT: usize = 0x34;
const SEGMENTS_AT: usize = 0x38;
const EFLAGS_AT: usize = 0x44;
const INTEGERS_AT: usize = 0x78;
const RIP_AT: usize = 0xF8;
const FLOAT_AT: usize = 0x100;
/// FXSAVE の像の中の MXCSR の欄。
const IMAGE_MXCSR_AT: usize = 24;
/// セグメント CS・DS・ES・FS・GS・SS。
const SEGMENTS: [u16; 6] = [0x33, 0x2B, 0x2B, 0x53, 0x2B, 0x2B];
/// ゲストが書ける RFLAGS のビットと、常に立てる割り込みの許し。
pub const USER_FLAGS: u32 = 0x003F_4DD7;
/// RFLAGS の割り込みの許し。
pub const INTERRUPTS: u32 = 0x200;
/// MXCSR の、予約でないビット。
const MXCSR_MASK: u32 = 0xFFFF;

/// 例外を配るときに、今の RSP の下へ置くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// CONTEXT の番地 (16 の倍数)。
    pub context: u64,
    /// EXCEPTION_RECORD の番地 (16 の倍数)。
    pub record: u64,
    /// EXCEPTION_POINTERS の番地 (16 の倍数)。ハンドラを呼ぶときの RSP もここ。
    pub pointers: u64,
}

impl Frame {
    /// RSP が `rsp` のときに置く所。
    ///
    /// # 契約
    /// - 後: 上から CONTEXT・EXCEPTION_RECORD・EXCEPTION_POINTERS を、重ならず 16 の倍数の番地に置く @test(sake-win64::context the_frame_lies_below_the_stack_pointer)
    ///
    /// 篩型で絞らない: 番地はどの値でも (下へ回り込む番地は書く所で触れられない)
    #[must_use]
    pub const fn below(rsp: u64) -> Frame {
        let context = rsp.wrapping_sub(CONTEXT_BYTES) & !15;
        let record = context.wrapping_sub(RECORD) & !15;
        Frame { context, record, pointers: record.wrapping_sub(POINTERS) }
    }

    /// EXCEPTION_POINTERS の中身 (EXCEPTION_RECORD と CONTEXT の番地)。
    ///
    /// # 契約
    /// - 後: `record`、`context` の順の 16 バイト @test(sake-win64::context the_frame_lies_below_the_stack_pointer)
    #[must_use]
    pub fn contents(self) -> [u8; 16] {
        (u128::from(self.record) | u128::from(self.context) << 64).to_le_bytes()
    }
}

/// `bytes` の `at` バイト目へ `value` を書く (範囲の外は書かない)。
fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    if let Some(slot) = bytes.get_mut(at..).and_then(|rest| rest.get_mut(..value.len())) {
        slot.copy_from_slice(value);
    }
}

/// `bytes` の `at` バイト目からの `N` バイト (範囲の外は 0)。
fn get<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).copied().absent(Absent::PastEnd, [0; N])
}

/// 汎用レジスタの CONTEXT の並び (番号の順) の位置と、そのレジスタ。
fn integers() -> impl Iterator<Item = (usize, Reg)> {
    (0u8..16).map(|number| (INTEGERS_AT.saturating_add(usize::from(number).saturating_mul(8)), Reg::from_bits(number)))
}

/// スレッドの状態 `cpu` の CONTEXT。
///
/// # 契約
/// - 後: ContextFlags が CONTEXT_FLAGS、デバッグレジスタが 0、セグメントが 64 ビットの値、汎用レジスタ・RIP・RFLAGS・MXCSR・FXSAVE の像が `cpu` @test(sake-win64::context a_context_gives_back_the_state) @test(sake::guests x64vectored::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの状態も並べるだけ
#[must_use]
pub fn encode(cpu: &Cpu) -> [u8; CONTEXT] {
    let mut out = [0u8; CONTEXT];
    put(&mut out, FLAGS_AT, &CONTEXT_FLAGS.to_le_bytes());
    put(&mut out, MXCSR_AT, &cpu.mxcsr.bits().to_le_bytes());
    for (at, segment) in SEGMENTS.into_iter().enumerate() {
        put(&mut out, SEGMENTS_AT.saturating_add(at.saturating_mul(2)), &segment.to_le_bytes());
    }
    put(&mut out, EFLAGS_AT, &cpu.flags.bits().to_le_bytes());
    for (at, reg) in integers() {
        put(&mut out, at, &cpu.reg(reg).to_le_bytes());
    }
    put(&mut out, RIP_AT, &cpu.rip.to_le_bytes());
    put(&mut out, FLOAT_AT, &sake_x64::context::saved(cpu, false));
    out
}

/// CONTEXT `bytes` の、その ContextFlags の部分を `cpu` へ読み戻す。
///
/// # 契約
/// - 後: 制御の部分 (RIP・RSP・RFLAGS はゲストが書けるビットに割り込みの許しを立てる)、整数の部分 (RSP を除く)、浮動小数点の部分 (FXSAVE の像。MXCSR は CONTEXT の欄の値) を読み戻し、他は変えない @test(sake-win64::context only_the_flagged_parts_are_read) @test(sake::guests x64vectored::the_default_host_matches_windows)
/// - 変える: cpu
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn decode(cpu: &mut Cpu, bytes: &[u8]) {
    let flags = u32::from_le_bytes(get(bytes, FLAGS_AT));
    if flags & CONTEXT_FLOATING_POINT == CONTEXT_FLOATING_POINT {
        let mxcsr = u32::from_le_bytes(get(bytes, MXCSR_AT)) & MXCSR_MASK;
        let mut image: [u8; FX_BYTES] = get(bytes, FLOAT_AT);
        put(&mut image, IMAGE_MXCSR_AT, &mxcsr.to_le_bytes());
        // 予約のビットは上で落としたので、読み込みは拒まれない。
        if sake_x64::context::restore(cpu, &image, false).is_err() {
            cpu.mxcsr = Mxcsr::INIT;
        }
    }
    if flags & CONTEXT_INTEGER == CONTEXT_INTEGER {
        for (at, reg) in integers().filter(|(_, reg)| *reg != Reg::Rsp) {
            cpu.set_reg(reg, u64::from_le_bytes(get(bytes, at)));
        }
    }
    if flags & CONTEXT_CONTROL == CONTEXT_CONTROL {
        for (at, reg) in integers().filter(|(_, reg)| *reg == Reg::Rsp) {
            cpu.set_reg(reg, u64::from_le_bytes(get(bytes, at)));
        }
        cpu.rip = u64::from_le_bytes(get(bytes, RIP_AT));
        cpu.flags = Flags::from_bits(u32::from_le_bytes(get(bytes, EFLAGS_AT)) & USER_FLAGS | INTERRUPTS);
    }
}
