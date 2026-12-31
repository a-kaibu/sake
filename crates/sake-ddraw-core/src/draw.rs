//! Direct3D の装置の描画と消去。面の画素はゲストのメモリで読み書きし、画面に見せる面と壊れた本体は、終わりに一度で頼む。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_raster::surface::plane::Rect;
use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::release::Free;
use crate::transfer::band::{self, Band};

mod arrays;
pub mod clear;
pub mod depths;
pub mod early;
pub mod execute;
mod hal;
mod image;
pub mod immediate;
mod meshed;
pub mod primitives;
pub mod process;
pub mod render;
mod transform;

/// 描いた後に外へ頼むこと。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// 画素を書いた面。排他の協調レベルの主面なら画面に見せる。順に並ぶ。
    pub present: Vec<u32>,
    /// 表から外したもの。
    pub free: Vec<Free>,
}

impl Ask for Shown {
    type Reply = ();
}

impl Shown {
    /// 面 `id` の矩形の行の帯を読む。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub(crate) fn read(state: &mut Surfaces<'_>, id: u32, rect: Rect) -> Result<Band, Halt> {
        band::read(state, id, rect)
    }

    /// 帯を書き戻し、後で画面に見せる。
    ///
    /// # Errors
    ///
    /// 書けなければ扱わない使い方。
    pub(crate) fn write(&mut self, state: &mut Surfaces<'_>, band: &Band) -> Result<(), Halt> {
        band::write(state, band)?;
        if !self.present.contains(&band.surface) {
            self.present.push(band.surface);
        }
        Ok(())
    }
}

/// 描く関数の手。
pub trait Painting {
    /// 引数の組。
    type Args: PortableArgs;

    /// 描いて戻り値を返す。外への頼みは `shown` に積む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn paint(state: &mut Surfaces<'_>, args: Self::Args, shown: &mut Shown) -> Result<u32, Halt>;
}

/// [`Painting`] を [`Operation`] にする。
pub struct Paint<T>(PhantomData<T>);

/// 頼みを待つ間に持つ戻り値。
#[derive(Clone, Copy, Debug, Save)]
pub struct Answered(u32);

impl<T: Painting> Operation for Paint<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Shown;
    type Next = Answered;

    fn start(mut state: Surfaces<'_>, args: T::Args) -> Result<Step<Shown, Answered>, Halt> {
        let mut shown = Shown::default();
        let value = T::paint(&mut state, args, &mut shown)?;
        Ok(if shown == Shown::default() { Step::Done(Answer::new(value)) } else { Step::Ask(shown, Answered(value)) })
    }

    fn resume(_: Surfaces<'_>, Answered(value): Answered, (): ()) -> Result<Step<Shown, Answered>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}

#[cfg(kani)]
mod proofs;
