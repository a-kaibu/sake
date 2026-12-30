//! 論理フォントの名前の欄と、LOGFONT の構造体の中の番地。

#[cfg(test)]
mod tests;

/// LOGFONTA の lfFaceName のバイト数。
pub const FACE_LEN: usize = 32;

/// 名前 `face` の、最初の NUL の前の多くても [`FACE_LEN`] - 1 バイトを入れた欄。後ろは 0。
///
/// # 契約
/// - 後: 欄の最後のバイトは 0 で、前は `face` の頭 @test(sake::translated guest::fonts::the_translated_run_matches_windows)
#[must_use]
pub fn kept_face(face: &[u8]) -> [u8; FACE_LEN] {
    let mut kept = [0u8; FACE_LEN];
    for (slot, &byte) in kept.iter_mut().take(const { FACE_LEN - 1 }).zip(face) {
        if byte == 0 {
            break;
        }
        *slot = byte;
    }
    kept
}

/// ゲストの構造体の先頭 `base` から `offset` バイト先の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 構造体の番地。
    pub base: u32,
    /// 先頭からのバイト数。
    pub offset: u32,
}

impl Field {
    /// 番地。アドレス空間の終わりを越えたら先頭へ回る (CPU の計算と同じ)。
    ///
    /// # 契約
    /// - 後: `base` + `offset` の下の 32 ビット @test(sake::guests japan::fontw::the_japanese_host_matches_windows)
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.offset)
    }
}
