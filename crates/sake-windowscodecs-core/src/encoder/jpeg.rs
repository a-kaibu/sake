//! JPEG に書ける画素の形式と、行を書き手に足す所。
//!
//! 形式の選び方は Windows 実機 (guest/wicencjpg.golden) で、共通の GUID の全てと、WIC に登録されたほかの形式と知らない
//! GUID について測った。

use sake_image::jpeg_write::{Fault, Header, Pixels, Writer};
use sake_image::{Format, Size};
use sake_num::{Absent, OrAbsent as _, guid};
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::format::{common, guid_of};
use crate::refusal::Refusal;

use super::asking::mismatched;
use super::{Coder, Draft};

#[cfg(test)]
mod tests;

/// JPEG に書ける画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 8 ビットの灰色。
    Gray8,
    /// 24 ビットの BGR。
    Bgr24,
    /// 32 ビットの CMYK。
    Cmyk32,
}

/// JPEG の辺の上限 (libjpeg の JPEG_MAX_DIMENSION)。
pub const LARGEST_SIDE: u32 = 65_500;

/// 共通の GUID でない形式のうち、灰色を選ぶもの。
const GRAYS: [[u8; 16]; 6] = [
    guid(0xE6CD0116_EEBA_4161_AA85_27DD9FB3A895),
    guid(0x1339F224_6BFE_4C3E_9302_E4F3A6D0CA2A),
    guid(0xA884022A_AF13_4C16_B746_619BF618B878),
    guid(0x4C9C9F45_1D89_4E31_9BC7_69343A0DCA69),
    guid(0xB8145053_2116_49F0_8835_ED844B205C51),
    guid(0x91B4DB54_2DF9_42F0_B449_2909BB3DF88E),
];

/// GUID `asked` の形式を頼まれた JPEG の SetPixelFormat が選ぶ形式。
///
/// # 契約
/// - 後: 灰色の形式は 8 ビットの灰色、CMYK の形式は CMYK、他と知らない GUID は BGR24 @test(every_kind_is_chosen_for_its_own_guid) @test(sake::guests wicencjpg::the_default_host_matches_windows)
#[must_use]
pub fn negotiated(asked: [u8; 16]) -> Kind {
    if GRAYS.contains(&asked) {
        return Kind::Gray8;
    }
    let [.., last] = asked;
    if asked != common(last) {
        return Kind::Bgr24;
    }
    match last {
        0x05..=0x08 | 0x0B | 0x11 | 0x13 | 0x3E | 0x3F => Kind::Gray8,
        0x1C | 0x1F | 0x21 | 0x27 | 0x2C | 0x2D | 0x2F | 0x35 => Kind::Cmyk32,
        _ => Kind::Bgr24,
    }
}

impl Kind {
    /// 形式の GUID。
    ///
    /// # 契約
    /// - 後: [`negotiated`] がその形式を選ぶ GUID @test(every_kind_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Kind::Gray8 => guid_of(Format::Gray8),
            Kind::Bgr24 => guid_of(Format::Bgr24),
            Kind::Cmyk32 => guid_of(Format::Cmyk32),
        }
    }

    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 形式のビット数の 8 分の 1 @test(every_kind_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Kind::Gray8 => 1,
            Kind::Bgr24 => 3,
            Kind::Cmyk32 => 4,
        }
    }

    /// WriteSource の源の形式 `from` をこの形式へ読み替えた出力を、Windows で測ったか。
    ///
    /// # 契約
    /// - 後: 灰色の書き手は白黒と灰色の源、色の書き手は色の源 @test(gray_and_color_sources_do_not_cross)
    #[must_use]
    pub const fn converts(self, from: Format) -> bool {
        match self {
            Kind::Gray8 => matches!(from, Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16),
            Kind::Bgr24 => matches!(from, Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb48 | Format::Rgba64),
            Kind::Cmyk32 => false,
        }
    }

    /// 書き手に渡す画素の並び。
    const fn pixels(self) -> Pixels {
        match self {
            Kind::Gray8 => Pixels::Gray,
            Kind::Bgr24 => Pixels::Bgr,
            Kind::Cmyk32 => Pixels::Cmyk,
        }
    }
}

/// 使えない表の絵は、以後の行も受けず STREAMWRITE になる。行の長さの食い違いは止まる。
const fn refused(draft: &mut Draft, fault: Fault) -> Result<Result<Vec<u8>, Refusal>, Halt> {
    match fault {
        Fault::Table => {
            draft.failed = true;
            Ok(Err(Refusal::StreamWrite))
        }
        Fault::Shape => Err(mismatched()),
    }
}

/// `draft` の形式 `kind` の JPEG に、詰めた行 `rows` を足し、書き出せるようになったファイルのバイトを返す。
///
/// # 契約
/// - 後: 返すのは [`Writer::rows`] の答え。使えない表は STREAMWRITE @test(sake::guests wicencjpg::the_default_host_matches_windows)
///   @test(sake::guests wicenccmyk::the_default_host_matches_windows)
/// - 失敗: 何も変えないのは止まるときだけ
pub(super) fn fed(draft: &mut Draft, kind: Kind, rows: &[u8]) -> Result<Result<Vec<u8>, Refusal>, Halt> {
    if draft.writer.is_none() {
        let Size { width, height } = draft.size.ok_or_else(mismatched)?;
        let [x, y] = draft.density.absent(Absent::Unset, [0, 0]).map(u16::try_from);
        let (Ok(x), Ok(y)) = (x, y) else { return Err(mismatched()) };
        let jfif = (!draft.settings.bare).then_some([x, y]);
        let header = Header { width, height, pixels: kind.pixels(), jfif, quality: draft.settings.quality, sampling: draft.settings.sampling };
        match Writer::new(&header, &draft.tables) {
            Ok(writer) => draft.writer = Some(Coder::Jpeg(Box::new(writer))),
            Err(fault) => return refused(draft, fault),
        }
    }
    let Some(Coder::Jpeg(writer)) = &mut draft.writer else { return Err(mismatched()) };
    match writer.rows(rows) {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(fault) => refused(draft, fault),
    }
}
