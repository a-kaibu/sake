//! SetPixelFormat で決まった、書き出す画素の形式。入れ物ごとに選び方が違う。

use sake_save::Save;

use super::{Container, Pixel, pixel, png};

/// 決まった画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Chosen {
    /// BMP の形式。
    Bmp(Pixel),
    /// PNG の形式。
    Png(png::Kind),
}

impl Chosen {
    /// `container` の書き手が、GUID `asked` を頼まれて選ぶ形式。
    ///
    /// # 契約
    /// - 後: 入れ物ごとの選び方の答え @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencpng::the_default_host_matches_windows)
    #[must_use]
    pub fn negotiated(container: Container, asked: [u8; 16]) -> Self {
        match container {
            Container::Bmp => Chosen::Bmp(pixel::negotiated(asked)),
            Container::Png => Chosen::Png(png::negotiated(asked)),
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
        }
    }
}
