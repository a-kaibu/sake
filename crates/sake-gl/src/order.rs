//! 今の文脈への一つの呼び出し ([`Order`])。リストは、これを作った順に取っておいて後で行う。
//! ゲストのメモリの値は、呼び出しを作るときに読んである。引数は渡されたまま持ち、確かめるのは行うとき。

use sake_geom::Point;
use crate::frame::Bounds;
use crate::frame::blit::Blit;
use crate::frame::draw::Stamp;
use crate::number::truncated;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::command::Command;
use crate::error::GlError;
use crate::image::Piece;
use crate::maps::{MapName, Table};
use crate::pixel::Store;
use crate::texture::Target;
use crate::texture::upload::{Place, Rect, Size};

/// 読んである画像の一行。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Row {
    /// 画像の先頭からのバイトの位置。
    #[save(1)]
    pub at: u64,
    /// そこからのバイト。
    #[save(2)]
    pub bytes: Vec<u8>,
}

/// 読んである画像。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Kept {
    /// 読んだときの並び。
    #[save(1)]
    pub store: Store,
    /// 位置の順の行。
    #[save(2)]
    rows: Vec<Row>,
}

impl Kept {
    /// 並び `store` で読んだ、位置の順の行 `rows`。
    ///
    /// # 契約
    /// - 後: 同じ行 @test(kept_images_answer_with_their_bytes)
    #[must_use]
    pub const fn new(store: Store, rows: Vec<Row>) -> Kept {
        Kept { store, rows }
    }

    /// 一行の一部 `piece` のバイト。
    ///
    /// # 契約
    /// - 後: 読んだ行の中のバイト。読んでいない所は空 @test(kept_images_answer_with_their_bytes)
    #[must_use]
    pub fn bytes(&self, piece: &Piece) -> &[u8] {
        let after = self.rows.partition_point(|row| row.at <= piece.at);
        let Some(row) = after.checked_sub(1).and_then(|last| self.rows.get(last)) else { return &[] };
        let from = piece.at.saturating_sub(row.at);
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(from.saturating_add(piece.len))) else { return &[] };
        row.bytes.get(from..to).absent(Absent::PastEnd, &[])
    }
}

/// 画像の大きさと、画素の形式と要素の型の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// 幅と高さ。
    #[save(1)]
    pub size: [i32; 2],
    /// 画素の形式の語。
    #[save(2)]
    pub format: u32,
    /// 要素の型の語。
    #[save(3)]
    pub kind: u32,
}

/// 一ビットずつの画像の、大きさと置き方 (glBitmap)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Bitmap {
    /// 幅と高さ。
    #[save(1)]
    pub size: [i32; 2],
    /// ラスタの位置に置く所。
    #[save(2)]
    pub origin: [f32; 2],
    /// 描いた後に動かす量。
    #[save(3)]
    pub step: [f32; 2],
}

impl Bitmap {
    /// ラスタの位置が窓の (x, y) のときの置き方。
    ///
    /// # 契約
    /// - 後: 位置から置く所を引いて切り下げた点に、等倍で置く @test(sake-gl order::tests::bitmaps_start_below_the_raster_position)
    #[must_use]
    pub fn stamp(&self, [x, y]: [f32; 2], bounds: Bounds) -> Stamp {
        let [left, bottom] = self.origin;
        let [x, y] = [(x - left).floor(), (y - bottom).floor()].map(truncated);
        Stamp::plain(Point { x, y }, bounds)
    }
}

/// 新しい段の引数 (glTexImage・glCopyTexImage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct NewLevel {
    /// 種類。
    #[save(1)]
    pub target: Target,
    /// 先の語。
    #[save(2)]
    pub word: u32,
    /// 段の番号。
    #[save(3)]
    pub level: i32,
    /// 中の形式の語。
    #[save(4)]
    pub internal: u32,
    /// 大きさ。
    #[save(5)]
    pub size: Size,
}

/// 段の一部の引数 (glTexSubImage・glCopyTexSubImage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OldLevel {
    /// 種類。
    #[save(1)]
    pub target: Target,
    /// 先の語。
    #[save(2)]
    pub word: u32,
    /// 段の番号。
    #[save(3)]
    pub level: i32,
    /// 替える所。
    #[save(4)]
    pub rect: Rect,
}

/// 色の表を置く引数 (glColorTableEXT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct NewTable {
    /// 先の語。
    #[save(1)]
    pub word: u32,
    /// 中の形式の語。
    #[save(2)]
    pub internal: u32,
    /// 色の数。
    #[save(3)]
    pub width: i32,
}

/// 色の表の一部を替える引数 (glColorSubTableEXT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OldTable {
    /// 先の語。
    #[save(1)]
    pub word: u32,
    /// 始まりの色。
    #[save(2)]
    pub start: i32,
    /// 色の数。
    #[save(3)]
    pub count: i32,
}

/// 今の文脈への一つの呼び出し。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Order {
    /// 状態だけを変えるもの。
    #[save(1)]
    Set(#[save(1)] Command),
    /// glRasterPos。
    #[save(2)]
    RasterAt(#[save(1)] [f32; 4]),
    /// glRect の、向かい合う角。
    #[save(3)]
    Rectangle(#[save(1)] [[f32; 2]; 2]),
    /// glEnd。
    #[save(4)]
    End,
    /// glDrawArrays・glDrawElements の、つなぎ方の語と、頂点までの呼び出し。
    #[save(21)]
    Batch(#[save(1)] u32, #[save(2)] Vec<Command>),
    /// glClear。
    #[save(5)]
    Clear(#[save(1)] u32),
    /// glAccum。
    #[save(6)]
    Accum(#[save(1)] u32, #[save(2)] f32),
    /// glCopyPixels (位置と大きさ、面)。
    #[save(7)]
    CopyPixels(#[save(1)] [i32; 4], #[save(2)] u32),
    /// glBlitFramebuffer。
    #[save(24)]
    Blit(#[save(1)] Blit),
    /// glDrawPixels。
    #[save(8)]
    DrawPixels(#[save(1)] Picture, #[save(2)] Kept),
    /// glBitmap。
    #[save(9)]
    DrawBits(#[save(1)] Bitmap, #[save(2)] Kept),
    /// glPolygonStipple。
    #[save(10)]
    Stipple(#[save(1)] [u32; 32]),
    /// glPixelMap。
    #[save(11)]
    PixelMap(#[save(1)] MapName, #[save(2)] Table),
    /// glTexImage (形式と型の語)。NULL の画像は `None`。
    #[save(12)]
    LoadTexture(#[save(1)] NewLevel, #[save(2)] [u32; 2], #[save(3)] Option<Kept>),
    /// glTexSubImage (形式と型の語)。
    #[save(13)]
    PutTexture(#[save(1)] OldLevel, #[save(2)] [u32; 2], #[save(3)] Kept),
    /// glColorTableEXT (形式と型の語)。確かめるだけの先は画像が無い。
    #[save(22)]
    ColorTable(#[save(1)] NewTable, #[save(2)] [u32; 2], #[save(3)] Option<Kept>),
    /// glColorSubTableEXT (形式と型の語)。
    #[save(23)]
    ColorSubTable(#[save(1)] OldTable, #[save(2)] [u32; 2], #[save(3)] Kept),
    /// glCopyTexImage。
    #[save(14)]
    CopyTexture(#[save(1)] NewLevel, #[save(2)] [i32; 2]),
    /// glCopyTexSubImage。
    #[save(15)]
    CopyTexturePart(#[save(1)] OldLevel, #[save(2)] [i32; 2]),
    /// glPrioritizeTextures (名前、優先度)。
    #[save(16)]
    Prioritize(#[save(1)] Vec<u32>, #[save(2)] Vec<f32>),
    /// glListBase。
    #[save(17)]
    ListBase(#[save(1)] u32),
    /// glCallList。
    #[save(18)]
    Call(#[save(1)] u32),
    /// glCallLists (基を足す前の名前)。
    #[save(19)]
    Calls(#[save(1)] Result<Vec<u32>, GlError>),
    /// glBegin と glEnd の間かを確かめてから記録する、引数の誤り。
    #[save(99)]
    Refuse(#[save(1)] GlError),
    /// 引数の誤り。
    #[save(20)]
    Raise(#[save(1)] GlError),
}

impl From<Command> for Order {
    fn from(command: Command) -> Order {
        Order::Set(command)
    }
}

impl Order {
    /// リストを作っている間も、取っておかずにすぐ行うか。
    ///
    /// # 契約
    /// - 後: glPixelStore・glFlush・glFinish と、確かめるだけの先への画像だけが真 @test(some_orders_are_never_kept) @test(sake::guests gllist::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn is_immediate(&self) -> bool {
        match self {
            Order::Set(command) => matches!(command, Command::PixelStore(..) | Command::Flush),
            Order::LoadTexture(new, ..) => matches!(Place::new(new.word), Ok(Place::Proxy(_))),
            Order::RasterAt(_) | Order::Rectangle(_) | Order::End | Order::Batch(..) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::Stipple(_) | Order::PixelMap(..)
            | Order::PutTexture(..) | Order::ColorTable(..) | Order::ColorSubTable(..) | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Prioritize(..) | Order::ListBase(_) | Order::Call(_) | Order::Calls(_) | Order::Raise(_) | Order::Refuse(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
