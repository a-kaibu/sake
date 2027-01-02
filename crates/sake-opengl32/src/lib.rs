//! opengl32: 3D の装置の無い機械の「GDI Generic」(OpenGL 1.1 のソフトウェアの実装) の関数と、その状態。
//!
//! 計算は [`sake_gl`]、ここはゲストのメモリと DC とスレッドとのつなぎ。測ったことは docs/measured/opengl32.md。

#[cfg(flux)]
extern crate flux_core;

mod arrays;
mod picking;
mod entries;
pub use entries::ENTRIES;
mod contexts;
pub mod glu;
mod extensions;
mod glsl;
mod formats;
mod fragment;
mod layers;
mod lighting;
mod lists;
pub(crate) mod needs;
mod images;
mod orders;
pub(crate) mod paint;
mod quadric;
mod query;
mod shapes;
mod teximages;
mod texnames;
mod textures;
mod transform;
mod vertex;
mod view;

use sake_user32::desk::Desk;
use sake_save::Save;

use kome::ProcessId;
use sake_gl::driver::Driver;
use sake_gl::query::GlString;

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::DllState as _;
use sake::win::leaf::{Hooks, Loans};
use sake::win::state;

use sake_gl::glu::GluString;


/// opengl32 の状態 (プロセスの [`sake::win::Windows`] の一部)。opengl32 を読み込んでから放すまでの間だけ続く。
#[derive(Debug, Default, Save)]
pub struct Opengl32 {
    /// 文脈と描く先と画素の形式。
    pub(crate) driver: Driver,
    /// glGetString の文字列の番地。まだ置いていなければ空。opengl32 を放しても残る。
    texts: Vec<(GlString, Va)>,
    /// glGetStringi の答える拡張の名前の番地 (番号の順)。
    extensions: Vec<Va>,
    /// glu32 の文字列の番地。まだ置いていなければ空。opengl32 を放しても残る。
    glu_texts: Vec<(GluString, Va)>,
}

/// 本体の出来事のうち受けるもの。
const HOOKS: Hooks = Hooks {
    thread_ended: Some(|loans, (win, _), thread| {
        lent(loans, win.process())?.driver.thread_exited(thread);
        Ok(())
    }),
    unloaded: Some(|loans, process| {
        lent(loans, process)?.driver.unload();
        Ok(())
    }),
    ..Hooks::NONE
};

/// プロセス `process` の opengl32 の状態。
fn lent<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Result<&'l mut Opengl32, End> {
    Ok(Opengl32::lend(loans, process).ok_or(state("opengl32 の状態"))?.0)
}

sake::win::leaf::leaf!(Opengl32, Opengl32, over Desk, entries &entries::ENTRIES, hooks HOOKS);

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &arrays::APIS,
    &picking::APIS,
    &contexts::APIS,
    &extensions::APIS,
    &formats::APIS,
    &fragment::APIS,
    &images::APIS,
    &layers::APIS,
    &lighting::APIS,
    &lists::APIS,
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
