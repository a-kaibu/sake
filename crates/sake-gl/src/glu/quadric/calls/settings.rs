//! GLUquadric の設定を変える関数 (gluQuadricDrawStyle など)。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Halt, Operation, Step};

use super::{DONE, INVALID_ENUM, Kept, ON_ERROR, report};
use crate::glu::quadric::{DrawStyle, Normals, Orientation};

/// GLUquadric の設定を一つ変える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// 描き方。
    Style(u32),
    /// 法線の作り方。
    Normals(u32),
    /// 法線の向き。
    Orientation(u32),
    /// テクスチャの座標を出すか (GLboolean は下の 8 ビット)。
    Textured(u32),
    /// 種類 `which` の関数。GLU_ERROR だけがある。
    Callback {
        /// 種類。
        which: u32,
        /// 関数の番地。
        target: u32,
    },
}

impl Setting {
    /// 変えた後の並び。知らない値は `None`。
    fn changed(self, mut kept: Kept) -> Option<Kept> {
        match self {
            Setting::Style(number) => kept.quadric.style = DrawStyle::from_number(number)?,
            Setting::Normals(number) => kept.quadric.normals = Normals::from_number(number)?,
            Setting::Orientation(number) => kept.quadric.orientation = Orientation::from_number(number)?,
            Setting::Textured(value) => kept.quadric.textured = value & 0xff != 0,
            Setting::Callback { which, target } => {
                if which != ON_ERROR {
                    return None;
                }
                kept.on_error = target;
            }
        }
        Some(kept)
    }
}

/// 引数から、変える番地と値を決める関数。
pub trait Setter: core::fmt::Debug + 'static {
    /// 引数の組。
    type Args: PortableArgs;

    /// 変える GLUquadric の番地と値。
    fn setting(args: Self::Args) -> (Va, Setting);
}

/// gluQuadricDrawStyle。
#[derive(Debug)]
pub struct Style;

/// gluQuadricNormals。
#[derive(Debug)]
pub struct Normal;

/// gluQuadricOrientation。
#[derive(Debug)]
pub struct Facing;

/// gluQuadricTexture。
#[derive(Debug)]
pub struct Texture;

/// gluQuadricCallback。
#[derive(Debug)]
pub struct Reporter;

impl Setter for Style {
    type Args = (Va, GlEnum);

    fn setting((quad, GlEnum(number)): Self::Args) -> (Va, Setting) {
        (quad, Setting::Style(number))
    }
}

impl Setter for Normal {
    type Args = (Va, GlEnum);

    fn setting((quad, GlEnum(number)): Self::Args) -> (Va, Setting) {
        (quad, Setting::Normals(number))
    }
}

impl Setter for Facing {
    type Args = (Va, GlEnum);

    fn setting((quad, GlEnum(number)): Self::Args) -> (Va, Setting) {
        (quad, Setting::Orientation(number))
    }
}

impl Setter for Texture {
    type Args = (Va, GlEnum);

    fn setting((quad, GlEnum(value)): Self::Args) -> (Va, Setting) {
        (quad, Setting::Textured(value))
    }
}

impl Setter for Reporter {
    type Args = (Va, GlEnum, Va);

    fn setting((quad, GlEnum(which), target): Self::Args) -> (Va, Setting) {
        (quad, Setting::Callback { which, target: target.get() })
    }
}

/// 設定を変える関数。知らない値は GLU_INVALID_ENUM を知らせる。
#[derive(Debug)]
pub struct Set<T: Setter>(PhantomData<T>);

impl<T: Setter> Operation for Set<T> {
    type Args = T::Args;
    type State<'a> = Guest<'a>;
    type Ask = Invoke;
    type Next = ();

    fn start(mut guest: Guest<'_>, args: T::Args) -> Result<Step<Invoke, ()>, Halt> {
        let (quad, setting) = T::setting(args);
        let old = Kept::read(&mut guest, quad)?;
        match setting.changed(old) {
            Some(new) => new.write(&mut guest, quad)?,
            None => {
                if let Some(invoke) = report(old.on_error, INVALID_ENUM) {
                    return Ok(Step::Ask(invoke, ()));
                }
            }
        }
        Ok(Step::Done(DONE))
    }

    fn resume(_: Guest<'_>, (): (), _: Returned) -> Result<Step<Invoke, ()>, Halt> {
        Ok(Step::Done(DONE))
    }
}
