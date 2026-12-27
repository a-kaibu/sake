//! 命令のオペランド: セグメント、番地の式、読み書きする場所と値。

use sake_save::Save;
use crate::state::{Reg, RegRef, Width};

/// メモリのオペランドに足すセグメントの基底。CS・DS・ES・SS の基底は 0 で、区別しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seg {
    /// 基底 0。
    Flat,
    /// FS。
    Fs,
    /// GS。
    Gs,
}

/// 番地の幅 (0x67 の接頭辞で 16 ビット)。メモリのオペランドの実効アドレスと、文字列命令・LOOP・JCXZ・
/// XLAT の使う ESI・EDI・ECX・EBX の幅を決める。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum AddrSize {
    /// 32 ビット (接頭辞なし)。
    #[save(1)]
    A32,
    /// 16 ビット (0x67)。実効アドレスは 2^16 で回り、文字列命令は SI・DI・CX を使う。
    #[save(2)]
    A16,
}

impl AddrSize {
    /// 実効アドレスに掛けるマスク。
    ///
    /// # 契約
    /// - 後: 32 ビットなら 0xFFFF_FFFF、16 ビットなら 0xFFFF @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self[@a]) -> u32[if a == AddrSize::A32 { 4294967295 } else { 65535 }])]
    pub const fn mask(self) -> u32 {
        match self {
            AddrSize::A32 => 0xFFFF_FFFF,
            AddrSize::A16 => 0xFFFF,
        }
    }

    /// 番地を数えるレジスタ (ESI・EDI・ECX・EBX) のこの幅の部分。
    ///
    /// # 契約
    /// - 後: 32 ビットなら `reg` の全体、16 ビットなら下位 16 ビット @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub const fn reg(self, reg: Reg) -> RegRef {
        match self {
            AddrSize::A32 => RegRef::full(reg),
            AddrSize::A16 => RegRef::low(Width::W16, reg),
        }
    }
}

/// SIB の指標に掛ける倍率の 2 の指数 (0 から 3)。
#[flux_rs::alias(type ScaleBits = u8{v: v < 4})]
pub type ScaleBits = u8;

/// メモリのオペランド: `seg:[(base + index * scale + disp) & addr.mask()]`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemRef {
    /// セグメント。
    pub seg: Seg,
    /// 基底のレジスタ。
    pub base: Option<Reg>,
    /// 指標のレジスタと、掛ける数の 2 の指数 (0 から 3)。
    pub index: Option<(Reg, ScaleBits)>,
    /// 変位。
    pub disp: u32,
    /// 番地の幅。16 ビットなら基底・指標・変位の和を 2^16 で回す。
    pub addr: AddrSize,
}

impl MemRef {
    /// 番地 `addr` そのもの (平らなセグメント、基底・指標なし、32 ビットの番地) を指す相手。
    ///
    /// # 契約
    /// - 後: どのレジスタの値でも、セグメントの基底を足した後の番地が `addr` になる相手 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn absolute(addr: u32) -> MemRef {
        MemRef { seg: Seg::Flat, base: None, index: None, disp: addr, addr: AddrSize::A32 }
    }
}

/// 読み書きできる場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// レジスタ。
    Reg(RegRef),
    /// メモリ。
    Mem(MemRef),
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 場所の内容。
    Place(Place),
    /// 即値 (命令の幅へ符号拡張・切り詰め済み)。
    Imm(u32),
}
