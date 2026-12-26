//! 書庫の初めの見出し (CFHEADER の固定の 36 バイト)。
//!
//! Windows 実機 (guest/fdiopen.golden) で測った: 36 バイトに足りなければ、また "MSCF" で始まらなければ、書庫でない。版は 1.3 だけを
//! 受ける (1.0 と 1.4 も断る)。

/// CFHEADER の固定の欄の大きさ。
pub const HEADER: usize = 36;

/// 受ける版 (上の桁が 1、下の桁が 3)。
const VERSION: u16 = 0x0103;

/// 旗: 前の書庫がある。
const PREVIOUS: u16 = 1;
/// 旗: 次の書庫がある。
const NEXT: u16 = 2;
/// 旗: 予備の場所がある。
const RESERVE: u16 = 4;

/// FDIIsCabinet が書庫について答える欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 書庫の大きさ (cbCabinet)。
    pub size: u32,
    /// まとまりの数。
    pub folders: u16,
    /// ファイルの数。
    pub files: u16,
    /// 書庫の組の番号。
    pub set: u16,
    /// 組の中の番号。
    pub index: u16,
    /// 旗。
    pub flags: u16,
}

/// 見出しを読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// 書庫でない。
    Foreign,
    /// 受けない版の書庫。
    Version(u16),
    /// 読めた見出し。
    Found(Header),
}

/// 2 バイトの小さい端の値。
const fn word(bytes: [u8; 2]) -> u16 {
    u16::from_le_bytes(bytes)
}

/// 読めたバイト `bytes` の見出し。
///
/// # 契約
/// - 後: 36 バイトでないか "MSCF" で始まらなければ `Foreign`、版が 1.3 でなければ `Version`、他は欄の値
///   @test(probe_reads_what_was_written) @test(sake::guests fdiopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かなければ書庫でない)
#[must_use]
pub fn probe(bytes: &[u8]) -> Probe {
    let Ok(&[m, s, c, f, _, _, _, _, s0, s1, s2, s3, _, _, _, _, _, _, _, _, _, _, _, _, minor, major, d0, d1, n0, n1, g0, g1, t0, t1, i0, i1]) = <&[u8; HEADER]>::try_from(bytes) else {
        return Probe::Foreign;
    };
    if [m, s, c, f] != *b"MSCF" {
        return Probe::Foreign;
    }
    let version = word([minor, major]);
    if version != VERSION {
        return Probe::Version(version);
    }
    Probe::Found(Header { size: u32::from_le_bytes([s0, s1, s2, s3]), folders: word([d0, d1]), files: word([n0, n1]), flags: word([g0, g1]), set: word([t0, t1]), index: word([i0, i1]) })
}

impl Header {
    /// FDICABINETINFO の 24 バイト: 大きさ、まとまりとファイルの数、組と書庫の番号、予備の場所・前・次の有無 (32 ビット)。
    ///
    /// # 契約
    /// - 後: 予備の場所は 0 か 1、前は旗の 1 の桁、次は旗の 2 の桁の値 @test(info_lays_out_the_fields) @test(sake::guests fdiopen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (写すだけ)
    #[must_use]
    pub fn info(self) -> [u8; 24] {
        let [s0, s1, s2, s3] = self.size.to_le_bytes();
        let [d0, d1] = self.folders.to_le_bytes();
        let [n0, n1] = self.files.to_le_bytes();
        let [t0, t1] = self.set.to_le_bytes();
        let [i0, i1] = self.index.to_le_bytes();
        let [r0, r1, r2, r3] = u32::from(self.flags & RESERVE != 0).to_le_bytes();
        let [p0, p1, p2, p3] = u32::from(self.flags & PREVIOUS).to_le_bytes();
        let [x0, x1, x2, x3] = u32::from(self.flags & NEXT).to_le_bytes();
        [s0, s1, s2, s3, d0, d1, n0, n1, t0, t1, i0, i1, r0, r1, r2, r3, p0, p1, p2, p3, x0, x1, x2, x3]
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
