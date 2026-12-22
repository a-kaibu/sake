//! 環境と状態の出し入れ (FNSTENV・FLDENV・FNSAVE・FRSTOR) の、保護モードと実モードの、32 ビットと 16 ビットの形。
//!
//! 32 ビットの形は 7 つの 32 ビットの語 (制御語、状態語、タグ語、FIP、FCS と FOP、FDP、FDS)、16 ビットの形は
//! 7 つの 16 ビットの語 (制御語、状態語、タグ語、FIP、FCS、FDP、FDS。FOP は無い)。FNSAVE・FRSTOR は環境の
//! 後に ST(0) から ST(7) の 80 ビットの値が続く。セレクタ (FCS・FDS) は 0 を書く (今の Intel の実機と同じ。
//! checks/x86-oracle)。
//!
//! 実モードの形は語の数と幅が同じで、FIP・FDP の語が線形番地の下位 16 ビット、FCS・FDS の語がその上の
//! ビット (ビット 12 から) と FOP (FCS の語の下位 11 ビット) を持つ (Intel SDM 1 巻の図 8-11・8-12)。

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
#[flux_rs::spec(fn(Layout[@l]) -> usize[if l == Layout::Bits32 || l == Layout::Real32 { 28 } else { 14 }])]
const fn env_bytes(layout: Layout) -> usize {
    match layout {
        Layout::Bits32 | Layout::Real32 => ENV_BYTES,
        Layout::Bits16 | Layout::Real16 => SHORT_ENV_BYTES,
    }
}

/// 環境の 7 つの語 (予約の上位を除く値)。
///
/// # 契約
/// - 後: 制御語、状態語、タグ語の後に、保護モードの形なら FIP、FOP (FCS の語の上位 16 ビット。16 ビットの形では 0)、FDP、0 (FDS)、実モードの形なら FIP の下位 16 ビット、FIP の上位 (ビット 12 から) と FOP、FDP の下位 16 ビット、FDP の上位 (ビット 12 から) @test(real_mode_environments_hold_linear_addresses) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: 配列の要素ごとの値は篩型に載せられない (語ごとの意味は契約の本文の通り)
#[flux_rs::spec(fn(&Fpu, Layout) -> [u32; _])]
fn words(fpu: &Fpu, layout: Layout) -> [u32; 7] {
    let opcode = u32::from(fpu.last_opcode & 0x7FF);
    let (ip, data) = (fpu.last_ip, fpu.last_data);
    let [ip, code, data, segment] = match layout {
        Layout::Bits32 => [ip, opcode << 16, data, 0],
        Layout::Bits16 => [ip, 0, data, 0],
        Layout::Real32 | Layout::Real16 => [ip & 0xFFFF, (ip >> 16) << 12 | opcode, data & 0xFFFF, (data >> 16) << 12],
    };
    [u32::from(fpu.control()), u32::from(fpu.status()), u32::from(fpu.tags()), ip, code, data, segment]
}

/// 環境を書いた像 (先頭の `env_bytes(layout)` バイト)。32 ビットの形の予約の上位 16 ビットは 1。
///
/// # 契約
/// - 後: 先頭に形 `layout` の環境を書いた像 (32 ビットの形は予約の上位 16 ビットが 1、16 ビットの形は各語の下位 16 ビット) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: どの状態の x87 も像に写し、配列のバイトごとの値は篩型に載せられない
#[flux_rs::spec(fn(&Fpu, Layout) -> [u8; _])]
fn environment(fpu: &Fpu, layout: Layout) -> [u8; IMAGE_BYTES] {
    let mut out = [0u8; IMAGE_BYTES];
    for (at, word) in words(fpu, layout).into_iter().enumerate() {
        // 値の入らない上位 16 ビットは 1: 保護モードの形では制御語・状態語・タグ語・FDS の語、実モードの形では
        // 制御語・状態語・タグ語・FIP・FDP の語。
        let reserved = match layout {
            Layout::Bits32 => matches!(at, 0 | 1 | 2 | 6),
            Layout::Real32 => matches!(at, 0 | 1 | 2 | 3 | 5),
            Layout::Bits16 | Layout::Real16 => false,
        };
        let word = if reserved { word | 0xFFFF_0000 } else { word };
        match layout {
            Layout::Bits32 | Layout::Real32 => {
                if let Some(chunk) = out.get_mut(at * 4..at * 4 + 4) {
                    chunk.copy_from_slice(&word.to_le_bytes());
                }
            }
            Layout::Bits16 | Layout::Real16 => {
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
#[flux_rs::spec(fn(&Fpu, layout: Layout[@l]) -> ([u8; _], usize[if l == Layout::Bits32 || l == Layout::Real32 { 108 } else { 94 }]))]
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
/// - 後: 制御語・状態語・タグ語・FIP・FDP を読み込み、FOP は保護モードの 16 ビットの形なら 0 にし、他は読む (保護モードの 16 ビットの形の FIP・FDP は上位 16 ビットを 0 にする) @test(x87_instructions_match_the_real_cpu) @test(real_mode_environments_hold_linear_addresses)
/// - 変える: fpu.control, fpu.empty, fpu.last_data, fpu.last_ip, fpu.last_opcode, fpu.status, fpu.top
#[flux_rs::spec(fn(fpu: &mut Fpu, bytes: &[u8][@len], layout: Layout[@l])
    requires len >= if l == Layout::Bits32 || l == Layout::Real32 { 28 } else { 14 })]
fn load_environment(fpu: &mut Fpu, bytes: &[u8], layout: Layout) {
    let word = |at: usize| -> u32 {
        match layout {
            Layout::Bits32 | Layout::Real32 => bytes.get(at * 4..at * 4 + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes),
            Layout::Bits16 | Layout::Real16 => bytes.get(at * 2..at * 2 + 2).and_then(|b| b.try_into().ok()).map_or(0, |b| u32::from(u16::from_le_bytes(b))),
        }
    };
    let low = |value: u32| u16::try_from(value & 0xFFFF).unwrap_or(0);
    fpu.set_control(low(word(0)));
    fpu.set_status(low(word(1)));
    fpu.set_tags(low(word(2)));
    // 線形番地の、語の下位 16 ビットと、次の語のビット 12 から 27 に分かれた上位。
    let joined = |low: u32, high: u32| (low & 0xFFFF) | ((high >> 12) << 16);
    (fpu.last_ip, fpu.last_opcode, fpu.last_data) = match layout {
        Layout::Bits32 => (word(3), low(word(4) >> 16) & 0x7FF, word(5)),
        // 保護モードの 16 ビットの形には FOP が無く、実機は 0 にする。
        Layout::Bits16 => (word(3), 0, word(5)),
        Layout::Real32 | Layout::Real16 => (joined(word(3), word(4)), low(word(4)) & 0x7FF, joined(word(5), word(6))),
    };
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
            Layout::Bits32 | Layout::Real32 => self.load_array(addr)?,
            Layout::Bits16 | Layout::Real16 => {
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
            Layout::Bits32 | Layout::Real32 => self.load_array(addr)?,
            Layout::Bits16 | Layout::Real16 => {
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
        for (layout, len) in [(Layout::Bits16, 94usize), (Layout::Bits32, 108), (Layout::Real16, 94), (Layout::Real32, 108)] {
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

    /// 実モードの形の語 (Intel SDM 1 巻の図 8-11・8-12)。番地は線形番地で、上位はビット 12 から。
    #[test]
    fn real_mode_environments_hold_linear_addresses() {
        let mut fpu = Fpu::INIT;
        (fpu.last_ip, fpu.last_opcode, fpu.last_data) = (0x1A_BCDE, 0x5F3, 0x0F_1234);
        let short = [0x7F, 0x03, 0, 0, 0xFF, 0xFF, 0xDE, 0xBC, 0xF3, 0xA5, 0x34, 0x12, 0x00, 0xF0];
        assert_eq!(environment(&fpu, Layout::Bits16.real()).get(..14), Some(&short[..]));
        let wide = [0xFFFF_037F, 0xFFFF_0000, 0xFFFF_FFFF, 0xFFFF_BCDE, 0x0001_A5F3, 0xFFFF_1234, 0x0000_F000u32];
        let written = environment(&fpu, Layout::Bits32.real());
        assert!(written.iter().copied().zip(wide.into_iter().flat_map(u32::to_le_bytes)).all(|(byte, want)| byte == want));
        // 32 ビットの形は線形番地の全てを、16 ビットの形は下位 20 ビットを読み戻す。
        for (layout, ip) in [(Layout::Real32, 0x1A_BCDE), (Layout::Real16, 0x0A_BCDE)] {
            let mut back = Fpu::INIT;
            load_environment(&mut back, &environment(&fpu, layout), layout);
            assert_eq!((back.last_ip, back.last_opcode, back.last_data), (ip, 0x5F3, 0x0F_1234), "{layout:?}");
        }
    }
}
