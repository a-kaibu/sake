//! ウィンドウと DC の描画先の作り方と、それだけの方法。物を作る・ウィンドウと DC を確かめる・描く画素を持ち直すのは
//! ホストへ頼む。

use sake_save::Save;
use sake_vector::form::{self, DPI, Format, LARGEST, TOO_LARGE};
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::{ComObject, Hdc};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::canvases::clips::Targets;
use crate::canvases::{Place, Target};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, put, refused, words};
use crate::made::{Factories, S_OK};

mod child;
mod creating;
mod methods;
#[cfg(test)]
mod tests;

pub use child::CreateCompatibleRenderTarget;
pub use creating::{CreateDcRenderTarget, CreateHwndRenderTarget};
pub use methods::{BindDc, CheckWindowState, Resize};

/// HRESULT_FROM_WIN32(ERROR_INVALID_WINDOW_HANDLE)。
const INVALID_WINDOW: u32 = 0x8007_0578;

/// 工場と描画先。
pub trait Hosting: Targets + Factories {}

impl<T: Targets + Factories> Hosting for T {}

/// ウィンドウと DC の描画先の方法の借りる状態。
pub struct Hosted<'a> {
    /// 工場と描画先。
    pub objects: &'a mut dyn Hosting,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 作る描画先の描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Canvas {
    /// ウィンドウ。
    Window {
        /// D2D1_RENDER_TARGET_TYPE。
        kind: u32,
        /// D2D1_RENDER_TARGET_USAGE。
        usage: u32,
        /// ウィンドウの番号。
        hwnd: u32,
        /// 画素の幅と高さ。
        pixels: [u32; 2],
    },
    /// DC。
    Dc {
        /// D2D1_RENDER_TARGET_TYPE。
        kind: u32,
        /// D2D1_RENDER_TARGET_USAGE。
        usage: u32,
    },
}

/// 作る描画先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 工場。
    pub factory: u32,
    /// 描く先。
    pub canvas: Canvas,
    /// 画素の形式。
    pub format: Format,
    /// 一インチの点の数。
    pub dots: [Real; 2],
}

/// 作る、合わせた描画先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// 親の描画先。
    pub parent: u32,
    /// 画素の幅と高さ。
    pub pixels: [u32; 2],
    /// 1/96 インチあたりの画素の数。
    pub scale: [Real; 2],
    /// 一インチの点の数。
    pub dots: [Real; 2],
    /// 画素の形式。
    pub format: Format,
    /// GDI と合わせることを頼んだか。
    pub gdi: bool,
}

/// ホストへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// ウィンドウがあれば 1。
    Exists(u32),
    /// ウィンドウを最小化してあるか。
    Minimized(u32),
    /// DC なら 1。
    IsDc(u32),
    /// 装置と描画先を作り、描画先のポインタを答える。
    Make(Plan),
    /// 描画先 `parent` と同じ装置に、新しいビットマップに描く描画先を作り、描画先のポインタを答える。
    Child(Child),
    /// 描画先に、大きさ `pixels` の新しい描く画素を持たせる。
    Renew {
        /// 描画先。
        target: u32,
        /// 画素の幅と高さ。
        pixels: [u32; 2],
    },
}

impl Ask for Wanted {
    type Reply = u32;
}

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Resumed {
    /// ウィンドウがあるかを確かめた後。
    Windowed {
        /// 工場。
        factory: u32,
        /// 描画先の記述。
        properties: [u32; 7],
        /// ウィンドウの記述。
        window: [u32; 4],
        /// 出力先。
        out: u32,
    },
    /// 作った描画先を書く。
    Made {
        /// 出力先。
        out: u32,
    },
    /// 最小化しているかを確かめた後。
    Checked {
        /// 描画先。
        this: u32,
    },
    /// DC かを確かめた後。
    Binding {
        /// 描画先。
        this: u32,
        /// DC。
        dc: u32,
        /// 長方形の左、上、右、下。
        rect: [u32; 4],
    },
    /// 描く画素を持ち直した後。
    Renewed,
}

type Stepped = Result<Step<Wanted, Resumed>, Halt>;

/// 番地 `this` の描画先。
fn target<'a>(hosted: &'a mut Hosted<'_>, this: u32) -> Result<&'a mut Target, Halt> {
    hosted.objects.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// HRESULT `code` を答える。
const fn done(code: u32) -> Stepped {
    Ok(Step::Done(Answer::new(code)))
}

/// NULL を書いて `code` を答える。
fn failed(hosted: &mut Hosted<'_>, out: u32, code: u32) -> Stepped {
    put(&mut hosted.guest, Va::new(out), &[0])?;
    done(code)
}

/// 作った描画先 `address` を書いて S_OK。
fn made(hosted: &mut Hosted<'_>, next: Resumed, address: u32) -> Stepped {
    let Resumed::Made { out } = next else { return Err(refused(D2d1Case::NotObject)) };
    put(&mut hosted.guest, Va::new(out), &[address])?;
    done(S_OK)
}
