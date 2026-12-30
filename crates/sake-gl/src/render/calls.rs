//! ゲストのメモリの画像を直に扱う関数: glDrawPixels・glBitmap・glReadPixels。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_winapi::args::{Coord, Extent, GlEnum};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::job::{Job, Reading, Source, bits_of};
use super::{Rendering, Stepped, submit};
use crate::context::Context;
use crate::driver::calls::Wgl;
use crate::driver::surfacing::{Surfaced, Surfacing};
use crate::error::GlError;
use crate::image::Image;
use crate::image::read::Drafted;
use crate::order::{Bitmap, Order, Picture};
use crate::view::View;

/// ゲストのメモリの画像を受ける関数。
pub trait Direct: core::fmt::Debug + 'static {
    /// 引数の組。
    type Args: PortableArgs;

    /// 始める。
    ///
    /// # Errors
    ///
    /// 読めない番地か、扱わない使い方。
    fn start(state: Wgl<'_>, args: Self::Args) -> Result<Step<Surfacing, Rendering>, Halt>;
}

/// [`Direct`] の関数。
#[derive(Debug)]
pub struct Images<T: Direct>(PhantomData<T>);

impl<T: Direct> Operation for Images<T> {
    type Args = T::Args;
    type State<'a> = Wgl<'a>;
    type Ask = Surfacing;
    type Next = Rendering;

    fn start(state: Wgl<'_>, args: T::Args) -> Result<Step<Surfacing, Rendering>, Halt> {
        T::start(state, args)
    }

    fn resume(state: Wgl<'_>, rendering: Rendering, replied: Surfaced) -> Result<Step<Surfacing, Rendering>, Halt> {
        unnamed(super::resume(state, rendering, replied))
    }
}

/// 関数の名前は表の行が付ける。
fn unnamed(stepped: Stepped) -> Result<Step<Surfacing, Rendering>, Halt> {
    stepped.map_err(|refusal| refusal.halt)
}

/// 画素を今の並びで読み、リストを作っているなら取っておき、そうでなければ直に描く。
fn drawn(mut state: Wgl<'_>, from: Va, image: impl FnOnce(&Context) -> Result<Image, GlError>, order: impl FnOnce(crate::order::Kept) -> Order, job: impl FnOnce(Source) -> Job) -> Result<Stepped, Halt> {
    let drafted = View { current: state.driver.current_state(state.thread), guest: state.guest.reborrow() }.drafted(from, image)?;
    Ok(match drafted {
        Drafted::Keep(kept) => submit(state, order(kept)),
        Drafted::Direct(store) => super::direct(state, job(Source::Guest(store, from))),
        Drafted::Nothing => Ok(Step::Done(Answer::new(0))),
    })
}

/// glBitmap。位置と進みは単精度の小数なので、引数は殻が読む。
///
/// # Errors
///
/// 読めない画像か、扱わない使い方。
pub fn bitmap(state: Wgl<'_>, bitmap: Bitmap, from: Va) -> Result<Stepped, Halt> {
    drawn(state, from, |_| bits_of(bitmap.size), |kept| Order::DrawBits(bitmap, kept), |source| Job::Bits(bitmap, source))
}

/// glDrawPixels。
#[derive(Debug)]
pub struct DrawPixels;

impl Direct for DrawPixels {
    type Args = (Extent, Extent, GlEnum, GlEnum, Va);

    fn start(state: Wgl<'_>, (Extent(width), Extent(height), GlEnum(format), GlEnum(kind), from): Self::Args) -> Result<Step<Surfacing, Rendering>, Halt> {
        let picture = Picture { size: [width, height], format, kind };
        unnamed(drawn(state, from, |context| super::job::drawn(context, picture), |kept| Order::DrawPixels(picture, kept), |source| Job::Pixels(picture, source))?)
    }
}

/// glReadPixels。
#[derive(Debug)]
pub struct ReadPixels;

impl Direct for ReadPixels {
    type Args = (Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va);

    fn start(state: Wgl<'_>, (Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(format), GlEnum(kind), out): Self::Args) -> Result<Step<Surfacing, Rendering>, Halt> {
        let size = [width, height];
        unnamed(super::direct(state, Job::Read(Reading { corner: [x, y], size, kind: [format, kind], out })))
    }
}
