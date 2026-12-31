//! usp10 (Uniscribe) の処理の関数と、その状態。
//!
//! この crate は `sake` を引かないので、実行の文脈は名指せない。文字と文字の種類の計算は `sake-usp10-core`、書体の引き方と描画は
//! `sake-gdi32-core` にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod cache;
pub mod cases;
pub mod digits;
pub mod itemize;
pub mod justify;
mod memory;
pub mod output;
pub mod position;
#[cfg(kani)]
mod proofs;
pub mod script;
pub mod shape;
pub mod strings;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_gdi32_core::lettering::Lettering;
use sake_gdi32_core::surface::Rgb;
use sake_gdi32_core::textdraw::Frame;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Coord, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Usp10Case;

/// usp10 の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Usp10State {
    /// 文字の種類の表と SCRIPT_CACHE を置いた領域の先頭 (最初に要ったときに確保する)。
    tables: Option<u32>,
    /// ゲストに渡した SCRIPT_CACHE (領域の中の区画の番地) から、覚えているものへ。
    caches: BTreeMap<u32, cache::Cache>,
    /// ゲストに渡した SCRIPT_STRING_ANALYSIS (ヒープのブロックの番地) から、測った文字列へ。
    strings: BTreeMap<u32, strings::Analysed>,
}

/// 選んだ文字の色。
#[derive(Clone, Copy, Debug)]
pub struct Selected {
    /// 文字の色 (COLOR_HIGHLIGHTTEXT)。
    pub ink: Rgb,
    /// 背景の色 (COLOR_HIGHLIGHT)。
    pub ground: Rgb,
}

/// 一度に描くグリフの並び。
#[derive(Debug)]
pub struct Line {
    /// 描く DC。
    pub dc: Hdc,
    /// 始まりの位置。
    pub at: (Coord, Coord),
    /// グリフの番号。
    pub glyphs: Vec<u16>,
    /// グリフごとの進み。
    pub steps: Vec<i32>,
    /// 描く範囲と色。
    pub frame: Frame,
}

/// usp10 の処理の関数の借りるもの。
pub trait Uniscribe {
    /// 自分の状態。
    fn own(&self) -> &Usp10State;

    /// 自分の状態を変えるために借りる。
    fn own_mut(&mut self) -> &mut Usp10State;

    /// gdi32 のフォントの表。
    fn fonts(&self) -> &dyn Lettering;

    /// DC `dc` のフォントを、字の幅を測るのに使った。
    fn used(&mut self, dc: Hdc);

    /// グリフの並びを描く。
    ///
    /// # Errors
    ///
    /// [`sake_gdi32_core::textdraw::glyph_run`] の拒むもの。
    fn draw(&mut self, line: Line) -> Result<(), Halt>;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 選んだ文字の色。
    fn selected(&self) -> Selected;

    /// 文字の種類の表と SCRIPT_CACHE を置く、`len` バイトの領域を確保する。
    ///
    /// # Errors
    ///
    /// 確保できない。
    fn reserve(&mut self, len: u32) -> Result<Va, Halt>;

    /// プロセスのヒープから `size` バイトのブロックを取る。取れなければ `None`。
    ///
    /// # Errors
    ///
    /// ヒープの覚えの失敗。
    fn take(&mut self, size: u32) -> Result<Option<u32>, Halt>;

    /// `start` のブロックを放す。ヒープのブロックでなければ偽。
    ///
    /// # Errors
    ///
    /// ヒープの覚えの失敗。
    fn give(&mut self, start: u32) -> Result<bool, Halt>;
}

/// 扱わない使い方 `case` で止まる。
fn refused(case: Usp10Case) -> Halt {
    Halt::Refused(case.into())
}

/// あるはずの `what` が無い。
const fn missing(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 最後のエラーを 0 にして `value` を答える。
const fn cleared(value: u32) -> Answer {
    Answer::fail(WinError::SUCCESS, value)
}
