//! セグメントのある x86: 16 ビットのコード (PC-98 の MS-DOS、16 ビットの Windows) の意味定義と参照実行器。
//!
//! 演算の意味 ([`crate::alu`]) と、セグメントに依らない命令 ([`crate::inst::Op`]) は、平らな 32 ビットの実行器
//! ([`crate::exec`]) と同じものを使う。ここが足すのは、番地にセグメントの基底・上限・権利を通すことと、スタック・
//! 分岐・セグメントのレジスタ・入出力のように、幅やセグメントで形の変わる命令だけである。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`inst`] | セグメントのある命令の意味定義 |
//! | [`crate::decode::segmented`] | バイト列から命令への解読 (既定の幅は CS が決める) |
//! | [`exec`] | 参照実行器 |
//!
//! セレクターが指すもの (実モードなら値 × 16、16 ビットの Windows なら記述子の表) と、入出力の口の向こうは、
//! [`World`] として外から渡す。

use sake_save::Save;
use crate::exec::Bus;
use crate::inst::AddrSize;
use crate::state::{Cpu, Width};

pub mod exec;
pub mod inst;

/// セグメントのレジスタ。命令の中の 3 ビットの番号の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegReg {
    /// ES。
    Es,
    /// CS。
    Cs,
    /// SS。
    Ss,
    /// DS。
    Ds,
    /// FS。
    Fs,
    /// GS。
    Gs,
}

impl SegReg {
    /// 全てのセグメントのレジスタ。番号の順。
    pub const ALL: [SegReg; 6] = [SegReg::Es, SegReg::Cs, SegReg::Ss, SegReg::Ds, SegReg::Fs, SegReg::Gs];

    /// 命令の中の番号の下位 3 ビットから決める。
    ///
    /// # 契約
    /// - 拒む: 番号の下位 3 ビットが 6・7 (レジスタが無い) なら `None`
    /// - 後: 番号のレジスタ (0 ES、1 CS、2 SS、3 DS、4 FS、5 GS) @test(segment_numbers_follow_the_encoding)
    ///
    /// 篩型で絞らない: 命令の生の番号なので、どのバイトも受け取って下位 3 ビットを読む
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<SegReg> {
        match bits % 8 {
            0 => Some(SegReg::Es),
            1 => Some(SegReg::Cs),
            2 => Some(SegReg::Ss),
            3 => Some(SegReg::Ds),
            4 => Some(SegReg::Fs),
            5 => Some(SegReg::Gs),
            _ => None,
        }
    }
}

/// セグメントに許された使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Rights {
    /// 読め、`writable` なら書ける。実モードのセグメントは CS も含めて全てこの形 (読み書きできる) で持つ。
    #[save(1)]
    Data {
        /// 書けるか。
        #[save(1)]
        writable: bool,
        /// 下へ伸びる (上限より後ろが使える)。スタックのための形。
        #[save(2)]
        down: bool,
    },
    /// コード。書けず、`readable` でなければ命令としてしか読めない。
    #[save(2)]
    Code {
        /// 読めるか。
        #[save(1)]
        readable: bool,
    },
    /// 使えない (保護モードの空のセレクターを入れた DS など)。どのアクセスも拒む。
    #[save(3)]
    Unusable,
}

/// セグメントへのアクセスの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
    /// 命令としての読み出し。
    Execute,
}

/// セグメントのレジスタの中身: セレクターと、読み込んだときに決まった基底・上限・権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Segment {
    /// セレクター。
    #[save(1)]
    pub selector: u16,
    /// 線形番地の基底。
    #[save(2)]
    pub base: u32,
    /// 使える最後の位置 (下へ伸びるセグメントでは、使えない最後の位置)。
    #[save(3)]
    pub limit: u32,
    /// 既定の幅。CS では番地とオペランド、SS ではスタックの位置 (SP か ESP)、下へ伸びるセグメントでは上の端を決める。
    #[save(4)]
    pub size: AddrSize,
    /// 使い方。
    #[save(5)]
    pub rights: Rights,
}

impl Segment {
    /// 実モードのセグメント: 基底はセレクター × 16、上限は 64 KiB、読み書きも実行もできる。
    ///
    /// # 契約
    /// - 後: セレクター `selector` の実モードのセグメント (基底は × 16、上限 0xFFFF、16 ビット、読み書きできる) @test(real_segments_are_sixteen_times_the_selector)
    ///
    /// 篩型で絞らない: セレクターは 16 ビットの全ての値
    #[must_use]
    pub fn real(selector: u16) -> Segment {
        Segment {
            selector,
            base: crate::u16_to_u32(selector) * 16,
            limit: 0xFFFF,
            size: AddrSize::A16,
            rights: Rights::Data { writable: true, down: false },
        }
    }

    /// 位置 `offset` から `len` バイトの線形番地。
    ///
    /// # 契約
    /// - 拒む: `touch` の権利が無いか、範囲の一バイトでもセグメントの外 (上限を超える、下へ伸びるなら上限以下か幅の端を超える) なら `None`
    /// - 後: 基底 + `offset` (2^32 で回る) @kani(segment_ranges_stay_inside_the_limits) @test(segment_limits_and_rights_refuse_the_same_accesses_as_the_manual)
    ///
    /// 篩型で絞らない: 番地は基底を足して 2^32 で回る値で、添字には使わない
    #[must_use]
    pub const fn linear(&self, Reach { offset, len }: Reach, touch: Touch) -> Option<u32> {
        let down = match (self.rights, touch) {
            (Rights::Data { down, .. }, Touch::Read | Touch::Execute) | (Rights::Data { writable: true, down }, Touch::Write) => down,
            (Rights::Code { .. }, Touch::Execute) | (Rights::Code { readable: true }, Touch::Read) => false,
            (Rights::Data { writable: false, .. } | Rights::Code { .. }, Touch::Write)
            | (Rights::Code { readable: false }, Touch::Read)
            | (Rights::Unusable, _) => return None,
        };
        let (first, last) = if down { (self.limit.checked_add(1), self.size.mask()) } else { (Some(0), self.limit) };
        let Some(first) = first else { return None };
        let Some(end) = offset.checked_add(len.saturating_sub(1)) else { return None };
        if offset < first || end > last { None } else { Some(self.base.wrapping_add(offset)) }
    }
}

/// 六つのセグメントのレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Segments {
    /// ES。
    #[save(1)]
    pub es: Segment,
    /// CS。
    #[save(2)]
    pub cs: Segment,
    /// SS。
    #[save(3)]
    pub ss: Segment,
    /// DS。
    #[save(4)]
    pub ds: Segment,
    /// FS。
    #[save(5)]
    pub fs: Segment,
    /// GS。
    #[save(6)]
    pub gs: Segment,
}

impl Segments {
    /// 六つとも同じセグメント。
    ///
    /// # 契約
    /// - 後: 六つのレジスタが全て `segment` @test(segment_registers_read_back_what_was_written)
    #[must_use]
    pub const fn all(segment: Segment) -> Segments {
        Segments { es: segment, cs: segment, ss: segment, ds: segment, fs: segment, gs: segment }
    }

    /// レジスタの中身。
    ///
    /// # 契約
    /// - 後: `reg` の中身 @test(segment_registers_read_back_what_was_written)
    #[must_use]
    pub const fn get(&self, reg: SegReg) -> &Segment {
        match reg {
            SegReg::Es => &self.es,
            SegReg::Cs => &self.cs,
            SegReg::Ss => &self.ss,
            SegReg::Ds => &self.ds,
            SegReg::Fs => &self.fs,
            SegReg::Gs => &self.gs,
        }
    }

    /// レジスタを書く。
    ///
    /// # 契約
    /// - 後: `reg` が `segment` で、他のレジスタは同じ @test(segment_registers_read_back_what_was_written)
    /// - 変える: self.es, self.cs, self.ss, self.ds, self.fs, self.gs
    pub const fn set(&mut self, reg: SegReg, segment: Segment) {
        match reg {
            SegReg::Es => self.es = segment,
            SegReg::Cs => self.cs = segment,
            SegReg::Ss => self.ss = segment,
            SegReg::Ds => self.ds = segment,
            SegReg::Fs => self.fs = segment,
            SegReg::Gs => self.gs = segment,
        }
    }
}

/// セグメントの中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// 始まりの位置。
    pub offset: u32,
    /// バイト数。
    pub len: u32,
}

/// 実モードで走り始める所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// 六つのセグメントのセレクター。
    pub selector: u16,
    /// 命令の位置。
    pub ip: u16,
}

/// セグメントのある CPU の状態。EIP は CS の中の位置 (線形番地ではない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SegCpu {
    /// 平らな実行器と共通の状態 (整数のレジスタ、x87、SSE)。FS・GS の基底とセレクターの欄は使わない。
    #[save(1)]
    pub cpu: Cpu,
    /// セグメントのレジスタ。
    #[save(2)]
    pub segments: Segments,
    /// 直前の命令が SS を書いたか、STI で割り込みを許した。次の一命令が終わるまで、外からの割り込みを届けない
    /// (SS と SP を続けて変える間に割り込みが入ると、スタックが壊れるため)。
    #[save(3)]
    pub holds_interrupts: bool,
}

impl SegCpu {
    /// 実モードで `selector:ip` から始まる状態 (他のセグメントもセレクター `selector`)。
    ///
    /// # 契約
    /// - 後: 整数のレジスタが 0、EIP が `ip`、六つのセグメントが実モードの `selector` @test(real_segments_are_sixteen_times_the_selector)
    ///
    /// 篩型で絞らない: どの番地からでも始めうる
    #[must_use]
    pub fn real(Start { selector, ip }: Start) -> SegCpu {
        SegCpu { cpu: Cpu::new(crate::u16_to_u32(ip)), segments: Segments::all(Segment::real(selector)), holds_interrupts: false }
    }
}

/// CPU の動く形。特権の要る命令の扱いと、x87 の環境の並びを決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 実モード。入出力・CLI・HLT などを全て許す。
    Real,
    /// 保護モードの利用者のコード (特権の段 3、IOPL 0)。特権の要る命令は #GP になる。
    User,
}

/// 命令の先頭で起きる CPU の例外。状態は命令の前のままで、EIP は命令の先頭を指す。値は誤りの番号 (セレクター)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    /// 0 で割った、または商が収まらない (#DE)。
    Divide(crate::alu::DivideError),
    /// BOUND の範囲の外 (#BR)。
    Bound,
    /// 命令として定義されていない (#UD)。
    InvalidOpcode,
    /// 不在のセグメント (#NP)。
    NotPresent(u16),
    /// スタックのセグメントの上限を超えた、または不在 (#SS)。
    Stack(u16),
    /// 上限・権利・特権の違反 (#GP)。
    Protection(u16),
    /// 隠していない x87 の例外 (#MF)。
    Float(crate::fpu::FloatPending),
    /// 隠していない SSE の例外 (#XM)。
    Simd(crate::f80::Exceptions),
}

impl Exception {
    /// 割り込みの番号。
    ///
    /// # 契約
    /// - 後: 例外の割り込みの番号 (#DE 0、#BR 5、#UD 6、#NP 11、#SS 12、#GP 13、#MF 16、#XM 19) @test(exceptions_have_the_architectural_vectors)
    ///
    /// 篩型で絞らない: 番号は腕ごとの定数で、割り込みの表の 256 の番号のどれか
    #[must_use]
    pub const fn vector(self) -> u8 {
        match self {
            Exception::Divide(_) => 0,
            Exception::Bound => 5,
            Exception::InvalidOpcode => 6,
            Exception::NotPresent(_) => 11,
            Exception::Stack(_) => 12,
            Exception::Protection(_) => 13,
            Exception::Float(_) => 16,
            Exception::Simd(_) => 19,
        }
    }
}

/// CPU の外: 線形番地のメモリ ([`Bus`])、セレクターの指すもの、入出力の口。
pub trait World: Bus {
    /// CPU の動く形。
    fn mode(&self) -> Mode;

    /// セレクターをセグメントのレジスタへ読み込んだときの中身。`now` は今の中身 (実モードは基底だけを変える)。
    #[flux_rs::spec(fn(&mut Self, SegReg, u16, Segment) -> Result<Segment, Exception>)]
    fn select(&mut self, reg: SegReg, selector: u16, now: Segment) -> Result<Segment, Exception>;

    /// 口 `port` から幅 `width` の値を読む。[`Mode::Real`] のときだけ呼ばれる。
    #[flux_rs::spec(fn(&mut Self, u16, Width) -> u32)]
    fn input(&mut self, port: u16, width: Width) -> u32;

    /// 口 `port` へ幅 `width` の値を書く。[`Mode::Real`] のときだけ呼ばれる。
    #[flux_rs::spec(fn(&mut Self, u16, Width, u32))]
    fn output(&mut self, port: u16, width: Width, value: u32);
}

/// 実モードのセレクターの読み込み ([`World::select`] の実モードの答え): 基底だけを × 16 に変え、上限と権利は保つ
/// (386 から後の CPU。保護モードで広げた上限が、実モードへ戻っても残る)。
///
/// # 契約
/// - 後: `now` のセレクターを `selector`、基底を × 16 にし、上限・幅・権利は同じ @test(real_segments_are_sixteen_times_the_selector)
///
/// 篩型で絞らない: セレクターは 16 ビットの全ての値
#[must_use]
pub fn select_real(selector: u16, now: Segment) -> Segment {
    Segment { selector, base: crate::u16_to_u32(selector) * 16, ..now }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_numbers_follow_the_encoding() {
        for (at, reg) in SegReg::ALL.into_iter().enumerate() {
            let bits = u8::try_from(at).unwrap();
            assert_eq!(SegReg::from_bits(bits), Some(reg));
            assert_eq!(SegReg::from_bits(bits | 0xF8), Some(reg));
        }
        assert_eq!((SegReg::from_bits(6), SegReg::from_bits(7)), (None, None));
    }

    #[test]
    fn segment_registers_read_back_what_was_written() {
        let mut segments = Segments::all(Segment::real(0));
        for (at, reg) in SegReg::ALL.into_iter().enumerate() {
            segments.set(reg, Segment::real(u16::try_from(at).unwrap() + 1));
        }
        for (at, reg) in SegReg::ALL.into_iter().enumerate() {
            assert_eq!(usize::from(segments.get(reg).selector), at + 1);
        }
        assert_eq!([segments.es, segments.cs, segments.ss, segments.ds, segments.fs, segments.gs].map(|segment| segment.selector), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn real_segments_are_sixteen_times_the_selector() {
        let segment = Segment::real(0xFFFF);
        assert_eq!((segment.base, segment.limit), (0xF_FFF0, 0xFFFF));
        // 1 MiB を超える最後の 64 KiB (HMA) にも届く。
        assert_eq!(segment.linear(Reach { offset: 0xFFFF, len: 1 }, Touch::Write), Some(0x10_FFEF));
        let wide = Segment { limit: u32::MAX, ..segment };
        assert_eq!(select_real(0x1234, wide), Segment { selector: 0x1234, base: 0x1_2340, ..wide });
        let cpu = SegCpu::real(Start { selector: 0x1000, ip: 0x20 });
        assert_eq!((cpu.cpu.eip, cpu.segments.cs.base, cpu.segments.ss.base, cpu.holds_interrupts), (0x20, 0x1_0000, 0x1_0000, false));
    }

    /// 上限と権利の表 (Intel SDM 3 巻の 5.3・5.5)。
    #[test]
    fn segment_limits_and_rights_refuse_the_same_accesses_as_the_manual() {
        let make = |limit, size, rights| Segment { selector: 0, base: 0x1000, limit, size, rights };
        let data = make(0x0FFF, AddrSize::A16, Rights::Data { writable: true, down: false });
        assert_eq!(data.linear(Reach { offset: 0x0FFE, len: 2 }, Touch::Read), Some(0x1FFE));
        assert_eq!(data.linear(Reach { offset: 0x0FFF, len: 2 }, Touch::Read), None);
        assert_eq!(data.linear(Reach { offset: u32::MAX, len: 2 }, Touch::Read), None);
        // 下へ伸びる形: 上限の次から、16 ビットなら 0xFFFF、32 ビットなら 0xFFFF_FFFF まで。
        let down = make(0x0FFF, AddrSize::A16, Rights::Data { writable: true, down: true });
        assert_eq!(down.linear(Reach { offset: 0x0FFF, len: 1 }, Touch::Write), None);
        assert_eq!(down.linear(Reach { offset: 0x1000, len: 1 }, Touch::Write), Some(0x2000));
        assert_eq!(down.linear(Reach { offset: 0xFFFF, len: 1 }, Touch::Write), Some(0x1_0FFF));
        assert_eq!(down.linear(Reach { offset: 0xFFFF, len: 2 }, Touch::Write), None);
        assert_eq!(Segment { size: AddrSize::A32, ..down }.linear(Reach { offset: 0x1_0000, len: 4 }, Touch::Write), Some(0x1_1000));
        assert_eq!(Segment { limit: u32::MAX, ..down }.linear(Reach { offset: u32::MAX, len: 1 }, Touch::Read), None);
        let allowed = |rights| [Touch::Read, Touch::Write, Touch::Execute].map(|touch| make(0xFFFF, AddrSize::A16, rights).linear(Reach { offset: 0, len: 1 }, touch).is_some());
        assert_eq!(allowed(Rights::Data { writable: false, down: false }), [true, false, true]);
        assert_eq!(allowed(Rights::Code { readable: true }), [true, false, true]);
        assert_eq!(allowed(Rights::Code { readable: false }), [false, false, true]);
        assert_eq!(allowed(Rights::Unusable), [false, false, false]);
    }

    #[test]
    fn exceptions_have_the_architectural_vectors() {
        let all = [
            Exception::Divide(crate::alu::DivideError::ByZero),
            Exception::Bound,
            Exception::InvalidOpcode,
            Exception::NotPresent(0),
            Exception::Stack(0),
            Exception::Protection(0),
            Exception::Float(crate::fpu::FloatPending::from_bits(1)),
            Exception::Simd(crate::f80::Exceptions::INVALID),
        ];
        assert_eq!(all.map(Exception::vector), [0, 5, 6, 11, 12, 13, 16, 19]);
    }
}
