//! 今の文脈への一つの呼び出し ([`Order`])。リストは、これを作った順に取っておいて後で行う。
//! ゲストのメモリの値は、呼び出しを作るときに読んである。引数は渡されたまま持ち、確かめるのは行うとき。

use sake_geom::Point;
use crate::frame::Bounds;
use crate::frame::blit::Blit;
use crate::frame::draw::Stamp;
use crate::number::truncated;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::shader::uniforms::Put;
use crate::command::Command;
use crate::error::GlError;
use crate::image::Piece;
use crate::maps::{MapName, Table};
use crate::pixel::Store;
use crate::texture::Target;
use crate::texture::upload::{Place, Rect, Size};

mod apply;
pub mod rect;
pub mod paint;
pub mod perform;
pub mod raster;

/// 読んである画像の一行。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Row {
    /// 画像の先頭からのバイトの位置。
    pub at: u64,
    /// そこからのバイト。
    pub bytes: Vec<u8>,
}

/// 読んである画像。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Kept {
    /// 読んだときの並び。
    pub store: Store,
    /// 位置の順の行。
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
    pub size: [i32; 2],
    /// 画素の形式の語。
    pub format: u32,
    /// 要素の型の語。
    pub kind: u32,
}

/// 一ビットずつの画像の、大きさと置き方 (glBitmap)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Bitmap {
    /// 幅と高さ。
    pub size: [i32; 2],
    /// ラスタの位置に置く所。
    pub origin: [f32; 2],
    /// 描いた後に動かす量。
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
    pub target: Target,
    /// 先の語。
    pub word: u32,
    /// 段の番号。
    pub level: i32,
    /// 中の形式の語。
    pub internal: u32,
    /// 大きさ。
    pub size: Size,
}

/// 段の一部の引数 (glTexSubImage・glCopyTexSubImage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OldLevel {
    /// 種類。
    pub target: Target,
    /// 先の語。
    pub word: u32,
    /// 段の番号。
    pub level: i32,
    /// 替える所。
    pub rect: Rect,
}

/// 色の表を置く引数 (glColorTableEXT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct NewTable {
    /// 先の語。
    pub word: u32,
    /// 中の形式の語。
    pub internal: u32,
    /// 色の数。
    pub width: i32,
}

/// 色の表の一部を替える引数 (glColorSubTableEXT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OldTable {
    /// 先の語。
    pub word: u32,
    /// 始まりの色。
    pub start: i32,
    /// 色の数。
    pub count: i32,
}

/// 今の文脈への一つの呼び出し。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Order {
    /// 状態だけを変えるもの。
    Set(Command),
    /// glRasterPos。
    RasterAt([f32; 4]),
    /// glRect の、向かい合う角。
    Rectangle([[f32; 2]; 2]),
    /// glEnd。
    End,
    /// glDrawArrays・glDrawElements の、つなぎ方の語と、頂点までの呼び出し。
    Batch(u32, Vec<Command>),
    /// glClear。
    Clear(u32),
    /// glAccum。
    Accum(u32, f32),
    /// glCopyPixels (位置と大きさ、面)。
    CopyPixels([i32; 4], u32),
    /// glBlitFramebuffer。
    Blit(Blit),
    /// glDrawPixels。
    DrawPixels(Picture, Kept),
    /// glBitmap。
    DrawBits(Bitmap, Kept),
    /// glPolygonStipple。
    Stipple([u32; 32]),
    /// glPixelMap。
    PixelMap(MapName, Table),
    /// glTexImage (形式と型の語)。NULL の画像は `None`。
    LoadTexture(NewLevel, [u32; 2], Option<Kept>),
    /// glTexSubImage (形式と型の語)。
    PutTexture(OldLevel, [u32; 2], Kept),
    /// glColorTableEXT (形式と型の語)。確かめるだけの先は画像が無い。
    ColorTable(NewTable, [u32; 2], Option<Kept>),
    /// glColorSubTableEXT (形式と型の語)。
    ColorSubTable(OldTable, [u32; 2], Kept),
    /// glGenerateMipmap。
    Mipmap(u32),
    /// glCopyTexImage。
    CopyTexture(NewLevel, [i32; 2]),
    /// glCopyTexSubImage。
    CopyTexturePart(OldLevel, [i32; 2]),
    /// glPrioritizeTextures (名前、優先度)。
    Prioritize(Vec<u32>, Vec<f32>),
    /// glListBase。
    ListBase(u32),
    /// glUseProgram。
    UseProgram(u32),
    /// glUniform。
    Uniform(Put),
    /// glCallList。
    Call(u32),
    /// glCallLists (基を足す前の名前)。
    Calls(Result<Vec<u32>, GlError>),
    /// glBegin と glEnd の間かを確かめてから記録する、引数の誤り。
    Refuse(GlError),
    /// 引数の誤り。
    Raise(GlError),
}

impl From<Command> for Order {
    fn from(command: Command) -> Order {
        Order::Set(command)
    }
}

impl Order {
    /// 頂点とその値を渡す呼び出しか。他の呼び出しは、描いた後の今の色を往復させる。
    ///
    /// # 契約
    /// - 後: 形を描く呼び出しと [`Command::gives_vertices`] の呼び出しが真 @test(sake::guests glfeedback::the_default_host_matches_windows)
    pub(crate) const fn gives_vertices(&self) -> bool {
        match self {
            Order::Set(command) => command.gives_vertices(),
            Order::Rectangle(_) | Order::End | Order::Batch(..) => true,
            Order::RasterAt(_) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::Stipple(_) | Order::PixelMap(..) | Order::LoadTexture(..) | Order::PutTexture(..)
            | Order::ColorTable(..) | Order::ColorSubTable(..) | Order::Mipmap(_) | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Prioritize(..) | Order::ListBase(_) | Order::UseProgram(_) | Order::Uniform(_) | Order::Call(_) | Order::Calls(_) | Order::Refuse(_) | Order::Raise(_) => false,
        }
    }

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
            | Order::PutTexture(..) | Order::ColorTable(..) | Order::ColorSubTable(..) | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Prioritize(..) | Order::ListBase(_) | Order::Call(_) | Order::Calls(_) | Order::Raise(_) | Order::Refuse(_) | Order::UseProgram(_) | Order::Uniform(_) | Order::Mipmap(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
