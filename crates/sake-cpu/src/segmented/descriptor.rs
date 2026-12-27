//! 記述子から作るセグメントと、六つのセグメントレジスタ。

use sake_save::Save;
use crate::inst::AddrSize;
use super::{SegReg};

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

/// 実モードのセレクターの読み込み ([`World::select`] の実モードの答え): 基底だけを × 16 に変え、上限と権利は保つ
/// (386 から後の CPU。保護モードで広げた上限が、実モードへ戻っても残る)。
///
/// # 契約
/// - 後: `now` のセレクターを `selector`、基底を × 16 にし、上限・幅・権利は同じ @test(real_segments_are_sixteen_times_the_selector)
#[must_use]
pub fn select_real(selector: u16, now: Segment) -> Segment {
    Segment { selector, base: crate::u16_to_u32(selector) * 16, ..now }
}
