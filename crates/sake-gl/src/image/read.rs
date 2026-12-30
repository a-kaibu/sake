//! 画像の画素をゲストのメモリか、リストに取っておいた行から読む。

use sake_geom::Span;
use sake_mem::guest::Va;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Image, Piece};
use crate::context::Context;
use crate::error::GlError;
use crate::memory::{Places, group_size};
use crate::number::{index, word};
use crate::order::{Kept, Row};
use crate::pixel::Store;
use crate::view::View;

/// 画像の一行の、読んだバイトと、一ビットの画像の初めの画素の位置。
pub type Line = (Vec<u8>, u8);

/// 読めたバイトと、途中で触れられなかったときの失敗。
pub type Part = (Vec<u8>, Option<Halt>);

/// 渡された画像の画素のある所と、並び。
pub enum Pixels<'a, 'g> {
    /// ゲストのメモリの番地。
    Guest(Store, Va, &'a mut Guest<'g>),
    /// リストに取っておいた行。
    Kept(&'a Kept),
}

impl Pixels<'_, '_> {
    /// 画像の並び (GL_UNPACK_*)。
    ///
    /// # 契約
    /// - 後: ゲストのメモリなら渡されたもの、取っておいた行なら読んだときのもの @test(sake::guests gllist::the_default_host_matches_windows)
    #[must_use]
    pub const fn store(&self) -> Store {
        match self {
            Pixels::Guest(store, ..) | Pixels::Kept(Kept { store, .. }) => *store,
        }
    }

    /// 画像の一行の一部 `piece` のバイト。途中で触れられなければ、その前の `group` の倍数のバイトと、失敗。
    ///
    /// # Errors
    ///
    /// 番地でない失敗。
    pub fn part(&mut self, piece: &Piece, group: u32) -> Result<Part, Halt> {
        match self {
            Pixels::Kept(kept) => Ok((kept.bytes(piece).to_vec(), None)),
            Pixels::Guest(_, base, guest) => {
                let start = piece.address(*base);
                match guest.read_vec(start, index(word(piece.len))) {
                    Ok(bytes) => Ok((bytes, None)),
                    Err(Halt::Fault(fault)) => {
                        // 前の続きも読めなければ、読めたバイトは無い。
                        let before = index(Places { start: start.get(), stride: group }.before(fault.addr));
                        let held = match guest.read_vec(start, before) {
                            Ok(held) => held,
                            Err(Halt::Fault(_)) => Vec::new(),
                            Err(halt) => return Err(halt),
                        };
                        Ok((held, Some(Halt::Fault(fault))))
                    }
                    Err(halt) => Err(halt),
                }
            }
        }
    }

    /// 画像の一行の一部 `piece` のバイト。触れられない画素のバイトは `order` の順に読み、初めに触れられないバイトの失敗にする。
    ///
    /// # Errors
    ///
    /// 読めない番地がある。
    pub fn hurried(&mut self, piece: &Piece, order: &[u32]) -> Result<Vec<u8>, Halt> {
        match self {
            Pixels::Kept(kept) => Ok(kept.bytes(piece).to_vec()),
            Pixels::Guest(_, base, guest) => {
                let start = piece.address(*base);
                let mut halt = match guest.read_vec(start, index(word(piece.len))) {
                    Ok(bytes) => return Ok(bytes),
                    Err(halt) => halt,
                };
                if let Halt::Fault(fault) = halt {
                    let group = Places { start: start.get(), stride: group_size(order) };
                    let pixel = Places::bytes(start.get()).at(group.before(fault.addr));
                    for offset in order {
                        if let Err(first) = guest.read_vec(Va::new(Places::bytes(pixel).at(*offset)), 1) {
                            halt = first;
                            break;
                        }
                    }
                }
                Err(halt)
            }
        }
    }

    /// 画像 `image` の行を全て読む。`order` があれば、触れられない画素をその順に読む。
    ///
    /// # Errors
    ///
    /// 読めない番地がある。
    pub fn lines(&mut self, order: Option<&[u32]>, image: &Image) -> Result<Vec<Line>, Halt> {
        let store = self.store();
        let mut rows = Vec::new();
        for row in 0..if image.width == 0 { 0 } else { image.height } {
            let piece = image.piece(&store, row, Span { start: 0, len: image.width });
            let bytes = match order {
                Some(order) => self.hurried(&piece, order)?,
                None => match self.part(&piece, image.unit(true))? {
                    (bytes, None) => bytes,
                    (_, Some(halt)) => return Err(halt),
                },
            };
            rows.push((bytes, piece.bit));
        }
        Ok(rows)
    }
}

/// 画像を受け取る関数の道。
pub enum Drafted {
    /// 何もしない (文脈が無いか、誤りを残した)。
    Nothing,
    /// 今行う。画素はこの並びでゲストのメモリから読む。
    Direct(Store),
    /// リストを作っている。読んだ行を取っておく。
    Keep(Kept),
}

/// 画像 `image` の全ての行を読んで取っておく。
fn keep(guest: &mut Guest<'_>, image: &Image, store: Store, from: Va) -> Result<Kept, Halt> {
    let mut rows = Vec::new();
    for row in 0..if image.width == 0 { 0 } else { image.height } {
        let piece = image.piece(&store, row, Span { start: 0, len: image.width });
        let (bytes, stopped) = Pixels::Guest(store, from, guest).part(&piece, 1)?;
        if let Some(halt) = stopped {
            return Err(halt);
        }
        rows.push(Row { at: piece.at, bytes });
    }
    Ok(Kept::new(store, rows))
}

#[cfg(test)]
mod tests;

impl View<'_> {
    /// リストを作っている間なら、`image` の答えの画像を番地 `from` から読んで取っておく。引数の合わない画像は読まない。
    ///
    /// # Errors
    ///
    /// 読めない番地がある。
    pub fn drafted(&mut self, from: Va, image: impl FnOnce(&Context) -> Result<Image, GlError>) -> Result<Drafted, Halt> {
        let Some((context, _)) = self.current.as_mut() else { return Ok(Drafted::Nothing) };
        let store = context.unpack;
        if context.draft.is_none() {
            return Ok(Drafted::Direct(store));
        }
        match image(context) {
            Ok(image) => Ok(Drafted::Keep(keep(&mut self.guest, &image, store, from)?)),
            // 大きさの決まらない画像は、いつでも同じ誤りになる呼び出しを取っておく。
            Err(error) => {
                self.raise(error);
                Ok(Drafted::Nothing)
            }
        }
    }
}
