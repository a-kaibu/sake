//! 絵の持つ色のコンテキストの中身。
//!
//! 全て Windows 実機 (guest/wiccc.golden) で測った。JPEG は ICC プロファイルを Exif の色の空間より先に並べる。分けた
//! プロファイルは、一つ目の区切りの言う数までを番号の順につなぎ、欠ければ数えない。

use super::inflate::{End, inflate};
use super::reach::{Profiles, iccp, walked};
use super::Container;

/// 絵の持つ色のコンテキストの一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Color {
    /// ICC プロファイル。
    Profile(Vec<u8>),
    /// Exif の色の空間の番号。
    Exif(u32),
    /// 中身を持たない色 (Windows に組み込みのプロファイルになる色の空間 2 と、測っていない作り)。
    Unheld,
}

/// JPEG の、走査より前の印から拾う色。
#[derive(Default)]
pub(super) struct Shades<'data> {
    /// ICC の区切りの番号・区切りの数・中身。
    parts: Vec<(u8, u8, &'data [u8])>,
    /// 初めの Exif の色の空間か、初めの読めない塊。
    space: Option<Result<Color, Profiles>>,
}

impl<'data> Shades<'data> {
    /// 印 `marker` の中身 `body` を見る。
    pub(super) fn segment(&mut self, marker: u8, body: &'data [u8]) {
        if marker == 0xe1 && self.space.is_none() && let Some(tiff) = body.strip_prefix(b"Exif\0\0") {
            self.space = super::jpeg::color_space(tiff).transpose();
        }
        if marker == 0xe2 && let Some((&[number, count], profile)) = body.strip_prefix(b"ICC_PROFILE\0").and_then(<[u8]>::split_first_chunk) {
            self.parts.push((number, count, profile));
        }
    }

    /// つないだプロファイル。
    fn profile(&self) -> Option<Vec<u8>> {
        let &(_, count, _) = self.parts.iter().find(|part| part.0 == 1)?;
        let mut whole = Vec::new();
        for number in 1..=count {
            whole.extend_from_slice(self.parts.iter().find(|part| part.0 == number)?.2);
        }
        Some(whole)
    }

    /// 持つ色を並び順に。
    ///
    /// # Errors
    ///
    /// Exif が読めないか、測っていない作り。
    pub(super) fn listed(self) -> Result<Vec<Color>, Profiles> {
        let profile = self.profile().map(Color::Profile);
        Ok(profile.into_iter().chain(self.space.transpose()?).collect())
    }
}

/// `container` の形式のファイル `data` の `frame` 番目の絵の持つ色を並び順に。BMP と GIF と、読めない Exif の JPEG は空。
///
/// # 契約
/// - 後: 数は [`super::Extras::profiles`] の数 @test(the_listed_colors_are_counted) @test(sake::guests wiccc::the_default_host_matches_windows)
#[must_use]
pub fn colors(container: Container, data: &[u8], frame: u32) -> Vec<Color> {
    match container {
        Container::Bmp | Container::Gif | Container::Ico => Vec::new(),
        Container::Tiff => super::tiff::colors(data, frame),
        Container::Png => iccp(data).map(inflated).into_iter().collect(),
        Container::Jpeg => match walked(data).0.listed() {
            Ok(listed) => listed,
            Err(Profiles::Listed(_) | Profiles::Broken(_) | Profiles::Unmeasured) => Vec::new(),
        },
    }
}

/// iCCP の塊の中身 (名前・0・圧縮の方法・zlib の流れ) のプロファイル。
fn inflated(body: &[u8]) -> Color {
    let stream = body.iter().position(|&byte| byte == 0).and_then(|end| body.get(end.checked_add(1)?..)?.split_first());
    match stream {
        Some((0, stream)) => {
            let flow = inflate(stream, &[], usize::MAX);
            if flow.end == End::Whole { Color::Profile(flow.data) } else { Color::Unheld }
        }
        Some(_) | None => Color::Unheld,
    }
}

#[cfg(test)]
mod tests;
