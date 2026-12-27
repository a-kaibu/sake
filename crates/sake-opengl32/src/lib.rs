//! opengl32: 3D の装置の無い機械の「GDI Generic」(OpenGL 1.1 のソフトウェアの実装) の関数と、その状態。
//!
//! 計算は [`sake_gl`]、ここはゲストのメモリと DC とスレッドとのつなぎ。測ったことは docs/measured/opengl32.md。

#[cfg(flux)]
extern crate flux_core;

mod answers;
mod arrays;
mod buffers;
mod borrowed;
pub mod cases;
mod commands;
mod contexts;
pub mod glu;
mod extensions;
mod blit;
mod fbo;
mod glsl;
mod formats;
mod fragment;
mod layers;
mod lighting;
mod lists;
pub(crate) mod needs;
mod images;
mod maps;
mod multi;
mod orders;
pub(crate) mod paint;
mod palette;
mod quadric;
mod query;
mod shapes;
mod teximages;
mod texnames;
mod textures;
mod transform;
mod vertex;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{ProcessId, ThreadId};
use sake_gl::format::Number;
use sake_gl::frame::Frame;
use sake_gl::query::GlString;
use sake_gl::shared::Shared;

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::DllState as _;
use sake::win::leaf::{Hooks, Loans};
use sake::win::state;

use sake_gl::held::{ContextHandle, Held};

use sake_gl::glu::GluString;

use self::contexts::{Current, FIRST_CONTEXT};
use self::answers::Target;

/// opengl32 の状態 (プロセスの [`sake::win::Windows`] の一部)。opengl32 を読み込んでから放すまでの間だけ続く。
#[derive(Debug, Save)]
pub struct Opengl32 {
    /// 描く先ごとに選んだ画素の形式。
    #[save(1)]
    formats: BTreeMap<Target, Number>,
    /// 文脈を今のものにしたことのある描く先の面 (前の面の画素は、描く先から読み直す)。
    #[save(2)]
    surfaces: BTreeMap<Target, Frame>,
    /// 文脈。
    #[save(3)]
    contexts: BTreeMap<ContextHandle, Held>,
    /// 組の文脈どうしが共にするもの。
    #[save(9, absent = BTreeMap::new())]
    shared: BTreeMap<ContextHandle, Shared>,
    /// スレッドごとの今の文脈。
    #[save(4)]
    current: BTreeMap<ThreadId, Current>,
    /// 次の文脈のハンドル。
    #[save(5)]
    next: u32,
    /// 形式の並びを使ったか (初めての成功だけが最後のエラーを残す)。
    #[save(6)]
    listed: bool,
    /// 描く先ごとの、次の入れ替えに知らせた四角 (glAddSwapHintRectWIN)。
    #[save(11, absent = BTreeMap::new())]
    hints: BTreeMap<Target, Vec<sake_gl::hint::HintRect>>,
    /// gdi32 の SetPixelFormat を呼んだか。opengl32 を放しても残る。
    #[save(7)]
    pub(crate) asked: bool,
    /// glGetString の文字列の番地。まだ置いていなければ空。opengl32 を放しても残る。
    #[save(8)]
    texts: Vec<(GlString, Va)>,
    /// glu32 の文字列の番地。まだ置いていなければ空。opengl32 を放しても残る。
    #[save(10, absent = Vec::new())]
    glu_texts: Vec<(GluString, Va)>,
}

impl Opengl32 {
    /// opengl32 が載っていないときと同じ状態にする (プロセスが放した)。
    ///
    /// # 契約
    /// - 後: 選んだ形式と文脈は無い。SetPixelFormat を呼んだことと、文字列の番地だけが残る @test(sake::guests pixopen::the_default_host_matches_windows)
    pub(crate) fn unload(&mut self) {
        let texts = core::mem::take(&mut self.texts);
        let glu_texts = core::mem::take(&mut self.glu_texts);
        *self = Opengl32 { asked: self.asked, texts, glu_texts, ..Opengl32::default() };
    }
}

impl Default for Opengl32 {
    fn default() -> Opengl32 {
        Opengl32 { formats: BTreeMap::new(), hints: BTreeMap::new(), surfaces: BTreeMap::new(), contexts: BTreeMap::new(), shared: BTreeMap::new(), current: BTreeMap::new(), next: FIRST_CONTEXT, listed: false, asked: false, texts: Vec::new(), glu_texts: Vec::new() }
    }
}

/// 本体の出来事のうち受けるもの。
const HOOKS: Hooks = Hooks {
    thread_ended: Some(|loans, (win, _), thread| {
        lent(loans, win.process())?.thread_exited(thread);
        Ok(())
    }),
    unloaded: Some(|loans, process| {
        lent(loans, process)?.unload();
        Ok(())
    }),
    ..Hooks::NONE
};

/// プロセス `process` の opengl32 の状態。
fn lent<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Result<&'l mut Opengl32, End> {
    Ok(Opengl32::lend(loans, process).ok_or(state("opengl32 の状態"))?.0)
}

sake::win::leaf::leaf!(Opengl32, Opengl32, over Desk, entries &extensions::ENTRIES, hooks HOOKS);

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &arrays::APIS,
    &contexts::APIS,
    &extensions::APIS,
    &formats::APIS,
    &fragment::APIS,
    &images::APIS,
    &layers::APIS,
    &lighting::APIS,
    &lists::APIS,
    &maps::APIS,
    &paint::APIS,
    &query::APIS,
    &shapes::APIS,
    &teximages::APIS,
    &texnames::APIS,
    &textures::APIS,
    &transform::APIS,
    &vertex::APIS,
];

impl sake::win::ctx::SetsLastError for Opengl32 {}
