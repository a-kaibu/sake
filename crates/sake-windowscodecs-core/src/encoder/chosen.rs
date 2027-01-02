//! SetPixelFormat で決まった、書き出す画素の形式。入れ物ごとに選び方が違う。

use crate::refusal::Refusal;
use sake_save::Save;

use sake_image::png_write::row_length;
use sake_winapi::step::Halt;

use super::asking::mismatched;
use super::asking::Wanted;
use super::{Container, Draft, Pixel, Tap, gif, jpeg, pixel, png};

/// 決まった画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Chosen {
    /// BMP の形式。
    Bmp(Pixel),
    /// PNG の形式。
    Png(png::Kind),
    /// JPEG の形式。
    Jpeg(jpeg::Kind),
    /// GIF の 8 ビットの索引。
    Gif,
}

impl Chosen {
    /// `container` の書き手が、GUID `asked` を頼まれて選ぶ形式。
    ///
    /// # 契約
    /// - 後: 入れ物ごとの選び方の答え @test(sake::guests wicencgif::the_default_host_matches_windows) @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencjpg::the_default_host_matches_windows)
    #[must_use]
    pub fn negotiated(container: Container, asked: [u8; 16]) -> Self {
        match container {
            Container::Bmp => Chosen::Bmp(pixel::negotiated(asked)),
            Container::Png => Chosen::Png(png::negotiated(asked)),
            Container::Jpeg => Chosen::Jpeg(jpeg::negotiated(asked)),
            Container::Gif => Chosen::Gif,
        }
    }

    /// パレットが要るか。
    ///
    /// # 契約
    /// - 後: 索引の形式だけ真 @test(sake::guests wicencpng::the_default_host_matches_windows)
    #[must_use]
    pub const fn indexed(self) -> bool {
        match self {
            Chosen::Bmp(pixel) => pixel.indexed(),
            Chosen::Png(kind) => kind.indexed(),
            Chosen::Jpeg(_) => false,
            Chosen::Gif => true,
        }
    }

    /// 形式の GUID。
    ///
    /// # 契約
    /// - 後: その形式の GUID @test(sake::guests wicencpng::the_default_host_matches_windows)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Chosen::Bmp(pixel) => pixel.guid(),
            Chosen::Png(kind) => kind.guid(),
            Chosen::Jpeg(kind) => kind.guid(),
            Chosen::Gif => png::Kind::Index8.guid(),
        }
    }

    /// 幅 `width` の一行のバイト数。BMP の行はここでは数えず `None`。
    ///
    /// # 契約
    /// - 後: 詰めた一行のバイト数 @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencjpg::the_default_host_matches_windows)
    #[must_use]
    pub fn row(self, width: u32) -> Option<usize> {
        match self {
            Chosen::Bmp(_) => None,
            Chosen::Png(kind) => row_length(width, kind.sample()),
            Chosen::Jpeg(kind) => width.checked_mul(kind.bytes()).map(sake_num::host_len),
            Chosen::Gif => Some(sake_num::host_len(width)),
        }
    }

    /// 書き手の区切り `bytes` を流れ `tap` へ書く頼み。PNG は書けたと知らされるまで、絵を失敗したことにしておく。
    ///
    /// # 契約
    /// - 後: JPEG は失敗を知らせる [`Wanted::Offer`]、ほかは [`Wanted::Append`] @test(sake::guests wicencjpgbig::the_default_host_matches_windows) @test(sake::guests wicencpngbig::the_default_host_matches_windows)
    pub(super) const fn sent(self, draft: &mut Draft, tap: Tap, bytes: Vec<u8>) -> Wanted {
        match self {
            Chosen::Jpeg(_) => Wanted::Offer { tap, bytes },
            Chosen::Bmp(_) | Chosen::Png(_) | Chosen::Gif => {
                draft.failed = true;
                Wanted::Append { tap, bytes }
            }
        }
    }

    /// `draft` の書き手に行 `rows` を足し、書き出せるようになったファイルのバイトを返す。
    ///
    /// # 契約
    /// - 拒む: BMP は書き手を持たないので止まる。GIF は [`gif::fed`] の拒むもの。他は [`png::fed`] と [`jpeg::fed`] の拒むもの
    /// - 後: 書き手の答え @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencjpg::the_default_host_matches_windows)
    /// - 失敗: 何も変えないのは止まるときだけ
    pub(super) fn fed(self, draft: &mut Draft, book: &mut gif::Book, rows: Vec<u8>) -> Result<Result<Vec<u8>, Refusal>, Halt> {
        match self {
            Chosen::Bmp(_) => Err(mismatched()),
            Chosen::Png(kind) => png::fed(draft, kind, rows).map(Ok),
            Chosen::Jpeg(kind) => jpeg::fed(draft, kind, &rows),
            Chosen::Gif => Ok(gif::fed(draft, book, &rows)),
        }
    }
}
