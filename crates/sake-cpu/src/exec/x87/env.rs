//! 環境と状態の出し入れ (FNSTENV・FLDENV・FNSAVE・FRSTOR) の、保護モードの 32 ビットと 16 ビットの形。
//!
//! 32 ビットの形は 7 つの 32 ビットの語 (制御語、状態語、タグ語、FIP、FCS と FOP、FDP、FDS)、16 ビットの形は
//! 7 つの 16 ビットの語 (制御語、状態語、タグ語、FIP、FCS、FDP、FDS。FOP は無い)。FNSAVE・FRSTOR は環境の
//! 後に ST(0) から ST(7) の 80 ビットの値が続く。セレクタ (FCS・FDS) は 0 を書く (今の Intel の実機と同じ。
//! checks/x86-oracle)。

use crate::fpu::{EXCEPTIONS, Fpu};
use crate::inst::MemRef;
use crate::inst::x87::Layout;

use super::super::{Bus, Ctx, Done, Exit, Saved, Store};

/// 32 ビットの形の環境のバイト数。
const ENV_BYTES: usize = 28;
/// 16 ビットの形の環境のバイト数。
const SHORT_ENV_BYTES: usize = 14;
/// 32 ビットの形の状態 (FNSAVE) のバイト数。
pub(crate) const IMAGE_BYTES: usize = ENV_BYTES + 80;

/// 形の環境のバイト数。
///
/// # 契約
/// - 後: 32 ビットの形は 28、16 ビットの形は 14 @flux
#[flux_rs::spec(fn(Layout[@l]) -> usize[if l == Layout::Bits32 { 28 } else { 14 }])]
const fn env_bytes(layout: Layout) -> usize {
    match layout {
        Layout::Bits32 => ENV_BYTES,
        Layout::Bits16 => SHORT_ENV_BYTES,
    }
}

/// 環境の 7 つの語 (上位を除く値)。
///
/// # 契約
/// - 後: 制御語、状態語、タグ語、FIP、FOP (FCS の語の上位 16 ビット)、FDP、0 (FDS)
///
/// 篩型で絞らない: 配列の要素ごとの値は篩型に載せられない (語ごとの意味は契約の本文の通り)
#[flux_rs::spec(fn(&Fpu) -> [u32; _])]
fn words(fpu: &Fpu) -> [u32; 7] {
    [
        u32::from(fpu.control()),
        u32::from(fpu.status()),
        u32::from(fpu.tags()),
        fpu.last_ip,
        u32::from(fpu.last_opcode & 0x7FF) << 16,
        fpu.last_data,
        0,
    ]
}

/// 環境を書いた像 (先頭の `env_bytes(layout)` バイト)。32 ビットの形の予約の上位 16 ビットは 1。
///
/// # 契約
/// - 後: 先頭に形 `layout` の環境を書いた像 (32 ビットの形は予約の上位 16 ビットが 1、16 ビットの形は各語の下位 16 ビットで FOP を書かない) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: どの状態の x87 も像に写し、配列のバイトごとの値は篩型に載せられない
#[flux_rs::spec(fn(&Fpu, Layout) -> [u8; _])]
fn environment(fpu: &Fpu, layout: Layout) -> [u8; IMAGE_BYTES] {
    let mut out = [0u8; IMAGE_BYTES];
    for (at, word) in words(fpu).into_iter().enumerate() {
        match layout {
            Layout::Bits32 => {
                // 制御語・状態語・タグ語・FDS の語の予約の上位 16 ビットは 1 (FIP・FCS と FOP・FDP は値そのもの)。
                let reserved = if matches!(at, 0 | 1 | 2 | 6) { 0xFFFF_0000 } else { 0 };
                if let Some(chunk) = out.get_mut(at * 4..at * 4 + 4) {
                    chunk.copy_from_slice(&(word | reserved).to_le_bytes());
                }
            }
            Layout::Bits16 => {
                // FCS の語は 16 ビットの形ではセレクタだけ (FOP は書かない)。
                let word = if at == 4 { 0 } else { word };
                let [b0, b1, _, _] = word.to_le_bytes();
                if let Some(chunk) = out.get_mut(at * 2..at * 2 + 2) {
                    chunk.copy_from_slice(&[b0, b1]);
                }
            }
        }
    }
    out
}

/// FNSAVE の像 (環境と ST(0) から ST(7) の値) と、そのバイト数。
///
/// # 契約
/// - 後: 形 `layout` の環境の後に ST(0) から ST(7) のレジスタの中身 (空きでも) を並べた像と、そのバイト数 (108 か 94) @test(x87_instructions_match_the_real_cpu)
#[flux_rs::spec(fn(&Fpu, layout: Layout[@l]) -> ([u8; _], usize[if l == Layout::Bits32 { 108 } else { 94 }]))]
pub(crate) fn image(fpu: &Fpu, layout: Layout) -> ([u8; IMAGE_BYTES], usize) {
    let mut out = environment(fpu, layout);
    let start = env_bytes(layout);
    // 八つは 7 以下と数える: 8 より小さいと書くと、写しが境界を一つ越えても外から見えず変異試験を生き残る。
    let mut i = 0u8;
    while i <= 7 {
        let at = start + crate::u8_to_usize(i) * 10;
        if let Some(slot) = out.get_mut(at..at + 10) {
            slot.copy_from_slice(&fpu.raw(i).to_bytes());
        }
        i += 1;
    }
    (out, start + 80)
}

/// 像の先頭の環境を読み込む。
///
/// # 契約
/// - 前: `bytes` は形 `layout` の環境のバイト数以上 @flux
/// - 後: 制御語・状態語・タグ語・FIP・FDP を読み込み、FOP は 32 ビットの形なら読み、16 ビットの形なら 0 にする (16 ビットの形の FIP・FDP は上位 16 ビットを 0 にする) @test(x87_instructions_match_the_real_cpu)
/// - 変える: fpu.control, fpu.empty, fpu.last_data, fpu.last_ip, fpu.last_opcode, fpu.status, fpu.top
#[flux_rs::spec(fn(fpu: &mut Fpu, bytes: &[u8][@len], layout: Layout[@l])
    requires len >= if l == Layout::Bits32 { 28 } else { 14 })]
fn load_environment(fpu: &mut Fpu, bytes: &[u8], layout: Layout) {
    let word = |at: usize| -> u32 {
        match layout {
            Layout::Bits32 => bytes.get(at * 4..at * 4 + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes),
            Layout::Bits16 => bytes.get(at * 2..at * 2 + 2).and_then(|b| b.try_into().ok()).map_or(0, |b| u32::from(u16::from_le_bytes(b))),
        }
    };
    let low = |value: u32| u16::try_from(value & 0xFFFF).unwrap_or(0);
    fpu.set_control(low(word(0)));
    fpu.set_status(low(word(1)));
    fpu.set_tags(low(word(2)));
    fpu.last_ip = word(3);
    // 16 ビットの形には FOP が無く、実機は 0 にする。
    fpu.last_opcode = match layout {
        Layout::Bits32 => low(word(4) >> 16) & 0x7FF,
        Layout::Bits16 => 0,
    };
    fpu.last_data = word(5);
}

/// FRSTOR の像 (形 `layout` の環境と ST(0) から ST(7) の値) を読み込む。
///
/// # 契約
/// - 後: 環境と ST(0) から ST(7) の値を読み込む (タグ語の空きは環境のまま) @test(x87_instructions_match_the_real_cpu)
/// - 変える: fpu
///
/// 篩型で絞らない: 像の 108 バイトはどの並びも読み込む
#[flux_rs::spec(fn(&mut Fpu, &[u8; _], Layout))]
pub(crate) fn load_image(fpu: &mut Fpu, bytes: &[u8; IMAGE_BYTES], layout: Layout) {
    let start = env_bytes(layout);
    load_environment(fpu, bytes, layout);
    let tags = fpu.tags();
    let mut i = 0u8;
    while i <= 7 {
        let at = start + crate::u8_to_usize(i) * 10;
        if let Some(Ok(value)) = bytes.get(at..at + 10).map(<[u8; 10]>::try_from) {
            fpu.set_st(i, crate::f80::F80::from_bytes(value));
        }
        i += 1;
    }
    // 値を書くと空きでなくなるので、環境のタグ語の空きを戻す。
    fpu.set_tags(tags);
}

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 拒む: セレクタが空のセグメントなら #GP
    /// - 後: FNSTENV: 命令の前の環境を形 `layout` で `mem` へ書く書き込みを返し、全ての例外を隠す @test(x87_instructions_match_the_real_cpu)
    /// - 変える: self.fpu
    /// - 失敗: 変えうる self.fpu — step は誤りのとき写しを捨てる
    pub(super) fn store_env(&mut self, mem: MemRef, layout: Layout) -> Result<Done, Exit> {
        let env = environment(&self.old.fpu, layout);
        let control = self.old.fpu.control();
        self.fpu().set_control(control | EXCEPTIONS);
        let bytes = env.get(..env_bytes(layout)).unwrap_or(&env);
        Ok(Done::store(Some(Store::bytes(self.address(mem)?, bytes))))
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FLDENV: `mem` の形 `layout` の環境を読み込む @test(x87_instructions_match_the_real_cpu)
    /// - 変える: self.bus, self.fpu
    /// - 失敗: 変えうる self.bus — Bus の失敗の理由 (読む前に抜ける)
    pub(super) fn load_env(&mut self, mem: MemRef, layout: Layout) -> Result<Done, Exit> {
        let addr = self.address(mem)?;
        let bytes: [u8; ENV_BYTES] = match layout {
            Layout::Bits32 => self.load_array(addr)?,
            Layout::Bits16 => {
                let short: [u8; SHORT_ENV_BYTES] = self.load_array(addr)?;
                let mut bytes = [0u8; ENV_BYTES];
                if let Some(head) = bytes.get_mut(..SHORT_ENV_BYTES) {
                    head.copy_from_slice(&short);
                }
                bytes
            }
        };
        load_environment(self.fpu(), &bytes, layout);
        Ok(Done::NOTHING)
    }

    /// # 契約
    /// - 拒む: セレクタが空のセグメントなら #GP
    /// - 後: FNSAVE: 命令の前の状態の像を形 `layout` で `mem` へ書く書き込み (書くときに作る) を返し、FNINIT する @test(x87_instructions_match_the_real_cpu)
    /// - 変える: self.fpu
    /// - 失敗: 何も変えない
    pub(super) fn save(&mut self, mem: MemRef, layout: Layout) -> Result<Done, Exit> {
        let addr = self.address(mem)?;
        self.fpu().init();
        Ok(Done::saved(Saved::X87 { addr, layout }))
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FRSTOR: `mem` の形 `layout` の環境と ST(0) から ST(7) の値を読み込む (タグ語の空きは環境のまま) @test(x87_instructions_match_the_real_cpu)
    /// - 変える: self.bus, self.fpu
    /// - 失敗: 変えうる self.bus — Bus の失敗の理由 (読む前に抜ける)
    pub(super) fn restore(&mut self, mem: MemRef, layout: Layout) -> Result<Done, Exit> {
        let addr = self.address(mem)?;
        let bytes: [u8; IMAGE_BYTES] = match layout {
            Layout::Bits32 => self.load_array(addr)?,
            Layout::Bits16 => {
                let short: [u8; SHORT_ENV_BYTES + 80] = self.load_array(addr)?;
                let mut bytes = [0u8; IMAGE_BYTES];
                if let Some(head) = bytes.get_mut(..SHORT_ENV_BYTES + 80) {
                    head.copy_from_slice(&short);
                }
                bytes
            }
        };
        load_image(self.fpu(), &bytes, layout);
        Ok(Done::NOTHING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f80::F80;

    /// 16 ビットの形の像は環境の 14 バイトと ST(0) から ST(7) の 80 バイト (94 バイト) で、その後ろは 0 のまま。
    /// 読み戻せば同じ値のレジスタになる (32 ビットの形も)。
    #[test]
    fn images_hold_exactly_eight_registers_after_the_environment() {
        let mut fpu = Fpu::INIT;
        for i in 0..8u8 {
            fpu.set_st(i, F80::from_bytes([i.wrapping_add(1); 10]));
        }
        for (layout, len) in [(Layout::Bits16, 94usize), (Layout::Bits32, 108)] {
            let (bytes, written) = image(&fpu, layout);
            assert_eq!(written, len);
            assert!(bytes.get(len..).is_some_and(|rest| rest.iter().all(|byte| *byte == 0)), "{layout:?}");
            let mut back = Fpu::INIT;
            load_image(&mut back, &bytes, layout);
            for i in 0..8u8 {
                assert_eq!(back.raw(i), fpu.raw(i), "{layout:?} ST({i})");
            }
        }
    }
}
