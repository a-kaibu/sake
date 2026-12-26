//! パイプの端を開いたときに得る権利。Windows 実機との照合は sake の guest/npname.c・guest/npstate.c の縦断試験。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// GENERIC_ALL と MAXIMUM_ALLOWED。
const EVERYTHING: u32 = 0x1000_0000 | 0x0200_0000;
/// GENERIC_READ。
const GENERIC_READ: u32 = 0x8000_0000;
/// GENERIC_WRITE。
const GENERIC_WRITE: u32 = 0x4000_0000;
/// CreateFile で求めて測った権利のビット (GENERIC_* と MAXIMUM_ALLOWED と、FILE_* と標準の権利)。
const MEASURED_ACCESS: u32 = 0xF200_0000 | 0x001F_01FF;

/// 端を開いたときに得た権利 (FILE_* の権利のビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Rights(u32);

/// サーバーの端から見た、流れの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ways {
    /// クライアントからの流れを読む。
    pub inward: bool,
    /// クライアントへの流れに書く。
    pub outward: bool,
}

impl Rights {
    /// FILE_READ_DATA。
    pub const READ: Rights = Rights(0x1);
    /// FILE_WRITE_DATA。
    pub const WRITE: Rights = Rights(0x2);
    /// FILE_READ_ATTRIBUTES。
    pub const READ_ATTRIBUTES: Rights = Rights(0x80);
    /// FILE_WRITE_ATTRIBUTES。
    pub const WRITE_ATTRIBUTES: Rights = Rights(0x100);
    /// 名前の無いパイプの読む端の権利。
    pub const READ_END: Rights = Rights::READ.with(Rights::READ_ATTRIBUTES).with(Rights::WRITE_ATTRIBUTES);
    /// 名前の無いパイプの書く端の権利。
    pub const WRITE_END: Rights = Rights::WRITE.with(Rights::READ_ATTRIBUTES).with(Rights::WRITE_ATTRIBUTES);

    /// 両方の権利。
    ///
    /// # 契約
    /// - 後: どちらかにある権利 @kani(pipe_rights) @test(union_and_containment_match_bit_sets)
    ///
    /// 篩型で絞らない: ビットの和は Flux の篩型に無い
    #[must_use]
    pub const fn with(self, other: Rights) -> Rights {
        Rights(self.0 | other.0)
    }

    /// `other` の権利を全て持つか。
    ///
    /// # 契約
    /// - 後: `other` の全てのビットがあるか @kani(pipe_rights) @test(union_and_containment_match_bit_sets)
    ///
    /// 篩型で絞らない: ビットの積は Flux の篩型に無い
    #[must_use]
    pub const fn has(self, other: Rights) -> bool {
        self.0 & other.0 == other.0
    }

    /// サーバーの端の権利: 読む向きがあれば GENERIC_READ、書く向きがあれば GENERIC_WRITE の指す権利。
    ///
    /// # 契約
    /// - 後: 読む向きなら READ と READ_ATTRIBUTES、書く向きなら WRITE と WRITE_ATTRIBUTES @kani(named_pipe_rights) @test(the_server_end_follows_the_directions)
    ///
    /// 篩型で絞らない: ビットの和は Flux の篩型に無い
    #[must_use]
    pub const fn served(Ways { inward, outward }: Ways) -> Rights {
        let read = if inward { Rights::READ.with(Rights::READ_ATTRIBUTES) } else { Rights(0) };
        let write = if outward { Rights::WRITE.with(Rights::WRITE_ATTRIBUTES) } else { Rights(0) };
        read.with(write)
    }

    /// CreateFile の求めた権利 `access` で得る権利。
    ///
    /// # 契約
    /// - 拒む: 測っていないビットがあれば `None`
    /// - 後: GENERIC_* を開いた権利。READ_ATTRIBUTES はいつも得る @kani(named_pipe_rights) @test(asked_rights_match_the_bitwise_count)
    ///
    /// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
    #[must_use]
    pub const fn asked(access: u32) -> Option<Rights> {
        if access & !MEASURED_ACCESS != 0 {
            return None;
        }
        let mut rights = Rights(access & 0x1FF).with(Rights::READ_ATTRIBUTES);
        if access & (EVERYTHING | GENERIC_READ) != 0 {
            rights = rights.with(Rights::READ);
        }
        if access & (EVERYTHING | GENERIC_WRITE) != 0 {
            rights = rights.with(Rights::WRITE).with(Rights::WRITE_ATTRIBUTES);
        }
        Some(rights)
    }
}
