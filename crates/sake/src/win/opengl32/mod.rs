//! opengl32: 3D の装置の無い機械の「GDI Generic」(OpenGL 1.1 のソフトウェアの実装) の関数と、その状態。
//!
//! 計算は [`sake_gl`]、ここはゲストのメモリと DC とスレッドとのつなぎ。測ったことは docs/measured/opengl32.md。

pub mod cases;
mod commands;
pub(in crate::win) mod contexts;
pub(in crate::win) mod formats;
mod fragment;
mod layers;
mod lighting;
pub(in crate::win) mod needs;
mod images;
mod maps;
pub(in crate::win) mod paint;
mod query;
pub(in crate::win) mod seen;
mod shapes;
mod transform;
mod vertex;

use std::collections::BTreeMap;

use kome::ThreadId;
use sake_gl::format::Number;
use sake_gl::frame::Frame;
use sake_gl::query::GlString;

use crate::guest::Va;
use crate::win::error::WinError;

use self::contexts::{Current, FIRST_CONTEXT, Held, Hglrc};
use self::formats::Target;

/// 形式を選んでいないか、形式が違う (ERROR_INVALID_PIXEL_FORMAT)。
pub(in crate::win) const INVALID_PIXEL_FORMAT: WinError = WinError::code::<2000>();

/// opengl32 の状態 (プロセスの [`crate::win::Windows`] の一部)。opengl32 を読み込んでから放すまでの間だけ続く。
#[derive(Debug)]
pub(in crate::win) struct Opengl32 {
    /// 描く先ごとに選んだ画素の形式。
    formats: BTreeMap<Target, Number>,
    /// 文脈を今のものにしたことのある描く先の面 (前の面の画素は、描く先から読み直す)。
    surfaces: BTreeMap<Target, Frame>,
    /// 文脈。
    contexts: BTreeMap<Hglrc, Held>,
    /// スレッドごとの今の文脈。
    current: BTreeMap<ThreadId, Current>,
    /// 次の文脈のハンドル。
    next: u32,
    /// 形式の並びを使ったか (初めての成功だけが最後のエラーを残す)。
    listed: bool,
    /// gdi32 の SetPixelFormat を呼んだか。opengl32 を放しても残る。
    pub(in crate::win) asked: bool,
    /// glGetString の文字列の番地。まだ置いていなければ空。opengl32 を放しても残る。
    texts: Vec<(GlString, Va)>,
}

impl Opengl32 {
    /// opengl32 が載っていないときと同じ状態にする (プロセスが放した)。
    ///
    /// # 契約
    /// - 後: 選んだ形式と文脈は無い。SetPixelFormat を呼んだことと、文字列の番地だけが残る @test(sake::guests pixopen::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn unload(&mut self) {
        let texts = core::mem::take(&mut self.texts);
        *self = Opengl32 { asked: self.asked, texts, ..Opengl32::default() };
    }
}

impl Default for Opengl32 {
    fn default() -> Opengl32 {
        Opengl32 { formats: BTreeMap::new(), surfaces: BTreeMap::new(), contexts: BTreeMap::new(), current: BTreeMap::new(), next: FIRST_CONTEXT, listed: false, asked: false, texts: Vec::new() }
    }
}

impl crate::win::ctx::DllState for Opengl32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.opengl32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.opengl32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Opengl32`] の [`crate::win::api::Dll::tables`])。win/opengl32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 12] = [
    &contexts::APIS,
    &formats::APIS,
    &fragment::APIS,
    &images::APIS,
    &layers::APIS,
    &lighting::APIS,
    &maps::APIS,
    &paint::APIS,
    &query::APIS,
    &shapes::APIS,
    &transform::APIS,
    &vertex::APIS,
];

impl crate::win::ctx::SetsLastError for Opengl32 {}
