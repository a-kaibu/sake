//! 点の無い所をつなぐ決め方 (SCANCTRL・SCANTYPE)。

/// 大きさごとの標本の補い方の決まり: prep の頭の命令が SCANCTRL と SCANTYPE に渡す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanControl {
    /// 補う大きさの上限 (em の画素の数)。
    pub(super) filled: u16,
    /// そのうち、輪郭の先端も補う (SCANTYPE 0) 大きさの上限。
    pub(super) stubs: u16,
}

impl ScanControl {
    /// prep の頭から読む。MS ゴシックの三つの面の prep は次の命令で始まる (OpenType の仕様の命令の番号)。
    ///
    /// ```text
    /// SVTCA[0]
    /// MPPEM <= filled なら { MPPEM <= stubs なら { SCANCTRL 0x1FF, SCANTYPE 0 } 他は { SCANCTRL 0x1FF, SCANTYPE 1 } }
    /// 他は { SCANCTRL 0 }
    /// ```
    ///
    /// # 契約
    /// - 拒む: 頭の命令がこの形でなければ `None`
    /// - 後: 二つの上限 @test(the_scan_control_comes_from_the_prep_program)
    pub(super) fn read(prep: &[u8]) -> Option<ScanControl> {
        let head: &[u8; 34] = prep.first_chunk()?;
        let limit = |at: usize| Some(u16::from_be_bytes([*head.get(at)?, *head.get(at.checked_add(1)?)?]));
        let found = ScanControl { filled: limit(3)?, stubs: limit(9)? };
        (*head == found.program()).then_some(found)
    }

    /// この上限を持つ prep の頭の命令。
    ///
    /// # 契約
    /// - 後: [`ScanControl::read`] の読む形の 34 バイト @test(the_scan_control_comes_from_the_prep_program)
    #[rustfmt::skip]
    pub(super) const fn program(self) -> [u8; 34] {
        const SVTCA: u8 = 0x00;
        const MPPEM: u8 = 0x4B;
        const PUSHB: u8 = 0xB0;
        const PUSHW: u8 = 0xB8;
        const LTEQ: u8 = 0x51;
        const IF: u8 = 0x58;
        const ELSE: u8 = 0x1B;
        const EIF: u8 = 0x59;
        const SCANCTRL: u8 = 0x85;
        const SCANTYPE: u8 = 0x8D;
        let ([f1, f0], [s1, s0]) = (self.filled.to_be_bytes(), self.stubs.to_be_bytes());
        [
            SVTCA,
            MPPEM, PUSHW, f1, f0, LTEQ, IF,
                MPPEM, PUSHW, s1, s0, LTEQ, IF,
                    PUSHW, 0x01, 0xFF, SCANCTRL, PUSHB, 0, SCANTYPE,
                ELSE,
                    PUSHW, 0x01, 0xFF, SCANCTRL, PUSHB, 1, SCANTYPE,
                EIF,
            ELSE,
                PUSHB, 0, SCANCTRL,
            EIF,
        ]
    }
}
