//! 主面への転送: クリッパのウィンドウの面を描き換える。

use sake_raster::geom::{Point, Size};
use sake_raster::surface::blit::{self, Source, Transfer};
use sake_raster::surface::plane::{Format, Plane, Rect};
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::objects::{Kind, Table};

/// ウィンドウのクライアントの画面の矩形と、見えるか。
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// クライアントの画面の矩形。
    pub client: Rect,
    /// 見えるか。
    pub visible: bool,
}

/// ウィンドウの描き換える部分。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    pub(super) hwnd: u32,
    /// ウィンドウの面の並び (青・緑・赤・0)。
    pub(super) face: Plane,
    /// クライアントの左上の画面の位置。
    pub(super) corner: Point<i32>,
    /// 書いてよい矩形。左上はクライアントの左上から数える。
    pub(super) part: Rect,
}

/// 主面 `this` に付けたクリッパのウィンドウのうち、画面の矩形 `to` に重なる見える部分。
pub(super) fn shown(table: &Table, this: u32, to: Rect, seen: Option<Seen>) -> Result<Option<Shown>, Halt> {
    let clipper = table.surface(this)?.clipper.ok_or(Halt::Refused(DdrawCase::PrimaryWithoutClipper.into()))?;
    let Kind::Clipper(clipper) = table.kind(clipper)? else { return Err(broken("主面のクリッパが無い")) };
    let hwnd = clipper.hwnd.ok_or(Halt::Refused(DdrawCase::ClipperWithoutWindowToPrimary.into()))?;
    let window = seen.ok_or(Halt::Refused(DdrawCase::ClipperDestroyedWindowToPrimary.into()))?;
    if !window.visible {
        return Ok(None);
    }
    let client = window.client;
    let Some(part) = to.overlap(client) else { return Ok(None) };
    let (width, height) = client.size();
    let face = Plane::packed(Size { width, height }, Format::Rgb32).ok_or(broken("ウィンドウの面の大きさ"))?;
    let corner = Point { x: client.left, y: client.top };
    let part = part.moved_back(corner).ok_or(broken("クライアントの中の矩形"))?;
    Ok(Some(Shown { hwnd: hwnd.0, face, corner, part }))
}

/// ウィンドウの面に描くもの。
#[derive(Debug)]
pub enum Job {
    /// 一つの値で塗る。
    Fill(u32),
    /// 転送元の帯から写す。
    Copy {
        /// 帯の内容。
        bytes: Vec<u8>,
        /// 帯の並び。
        plane: Plane,
        /// 帯のすぐ前の 3 バイト。
        lead: [u8; 3],
        /// 写し方。
        transfer: Transfer,
    },
}

/// ウィンドウの面の描き換え。
#[derive(Debug)]
pub struct Drawing {
    /// ウィンドウ。
    pub hwnd: u32,
    /// ウィンドウの面の並び (青・緑・赤・0)。
    pub face: Plane,
    /// クライアントの左上の画面の位置。
    pub corner: Point<i32>,
    /// 書いてよい矩形。
    pub part: Rect,
    /// 描くもの。
    pub job: Job,
}

impl Drawing {
    /// ウィンドウの面の画素 `pixels` (長さは面の並びのもの) を描き換える。
    ///
    /// # Errors
    ///
    /// 確かめた転送ができなければ内部の不変条件の違反。
    ///
    /// # 契約
    /// - 後: 塗るか写した後、書いた矩形の上のバイトを消す @test(sake::guests ddclip::the_default_host_matches_windows)
    pub fn apply(&self, pixels: &mut [u8]) -> Result<(), Halt> {
        match &self.job {
            Job::Fill(value) => blit::fill(pixels, self.face, self.part, *value),
            // 転送先の矩形は画面よりどれだけ大きくてもよいので、クライアントに重なる画素だけを計算する。
            Job::Copy { bytes, plane, lead, transfer } => blit::stretch(pixels, self.face, self.corner, Source { bytes, plane: *plane, lead: *lead }, *transfer, None),
        }
        .ok_or(broken("確かめた転送ができない"))?;
        blit::clear_high_bits(pixels, self.face, self.part).ok_or(broken("ウィンドウの面の画素"))
    }
}
