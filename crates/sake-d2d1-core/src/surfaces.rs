//! 面のビットマップの作り方と、文脈の描く先の入れ替え。面の資源を調べる・作る・参照を持つのはホストへ頼む。

use crate::held::Backing;
use sake_d3d11_core::lives::Id;
use sake_save::Save;
use sake_vector::form::Format;
use sake_vector::image::Image;
use sake_vector::real::Real;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step};

use crate::References;
use crate::canvases::Target;
use crate::canvases::clips::Targets;
use crate::made::Factories;
use crate::lists::{Lists, State};
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::answers::hresult;
use crate::surface::Shared;
use crate::{Refused, made::S_OK};

mod making;
mod retargeting;
mod sharing;
mod straight;
#[cfg(test)]
mod tests;

pub use making::{CreateBitmapFromSurface, CreateOwnBitmap, GetSurface};
pub use retargeting::SetTarget;
pub use sharing::{CreateSharedBitmap, Described, Original, Wish, wished};
pub use straight::{CreateContextAlone, CreateSurfaceTarget};


/// 番地の物は装置でない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotDevice;

/// 描画先と、装置の物。
pub trait Surfaces: Targets + Factories + Lists + References {
    /// 物 `at` の装置。
    fn maker(&self, at: u32) -> Option<u32>;
    /// 装置 `device` の元の Direct3D 11 の装置。Direct3D 10 の装置から作っていれば `None`。
    ///
    /// # Errors
    /// 装置でなければ [`NotDevice`]。
    fn source(&mut self, device: u32) -> Result<Option<Id>, NotDevice>;
    /// ビットマップ `at`。ビットマップでなければ `None`。
    fn bitmap_at(&self, at: u32) -> Option<Backing<Shared>>;
    /// 面を持たないビットマップ `at` の値。
    fn original(&self, at: u32) -> Option<Original>;
}

/// 面の方法の借りる状態。
pub struct Surfacing<'a> {
    /// 描画先と装置の物。
    pub objects: &'a mut dyn Surfaces,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 面の資源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// 資源の番号。
    pub id: Id,
    /// 画素の幅と高さ。
    pub pixels: [u32; 2],
    /// DXGI_FORMAT。
    pub format: u32,
    /// 結び付け (D3D11_BIND_FLAG)。
    pub bind: u32,
}

/// 作る、面を描く先にした文脈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Straight {
    /// 工場。無ければ、文脈の装置だけが持つ新しい工場。
    pub maker: Option<u32>,
    /// 面の装置。
    pub source: Id,
    /// 面の資源。
    pub found: Found,
    /// 描く先にする面のビットマップの形式と選択肢。無ければ描く先の無い文脈。
    pub shown: Option<(Format, u32)>,
    /// 一インチの点の数。
    pub dots: [Real; 2],
}

/// ホストへの頼み。答えの無い頼みの答えは [`Replied::Word`] の 0。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanting {
    /// ビットマップ `data` と画素を分け合うビットマップを、物 `maker` と同じ装置に作る。
    Share {
        /// 物。
        maker: u32,
        /// 元のビットマップ。
        data: u32,
        /// 横と縦の一インチの点の数。
        dots: [Real; 2],
    },
    /// IDXGISurface `surface` の資源を調べる。`source` は装置の元の Direct3D 11 の装置。
    Find {
        /// IDXGISurface。
        surface: u32,
        /// 装置の元の装置。
        source: Option<Id>,
    },
    /// 装置 `source` に中身が 0 の面を作る。
    Own {
        /// Direct3D 11 の装置。
        source: Id,
        /// 画素の幅と高さ。
        pixels: [u32; 2],
        /// DXGI_FORMAT。
        format: u32,
        /// 面の始めの画素。無ければ中身は 0。
        seed: Option<Image>,
    },
    /// 面のビットマップの今の画素を、描く源として読む。
    Snapshot(u32),
    /// 面のビットマップの読んだ画素を面に書き戻して、捨てる。
    Store(u32),
    /// 物 `maker` と同じ装置の、面を持たないビットマップを作る。
    Plain {
        /// 物。
        maker: u32,
        /// 画素。
        image: Image,
        /// 横と縦の一インチの点の数。
        dots: [Real; 2],
        /// D2D1_BITMAP_OPTIONS。
        options: u32,
    },
    /// 呼んだプログラムに見せる画素の区画を、このバイト数で取る。0 は取れない。
    Allocate(u32),
    /// 画素の区画を返す。
    Free(u32),
    /// 物 `maker` と同じ装置の、面のビットマップを作る。`retain` なら先に面の参照を持つ。
    Make {
        /// 物。
        maker: u32,
        /// ビットマップ。
        held: Shared,
        /// 面の参照を持つか。
        retain: bool,
    },
    /// IDXGISurface `surface` を持つ Direct3D 11 の装置を調べる。
    Source(u32),
    /// 面を描く先にした文脈を作り、ポインタを答える。
    Build(Straight),
    /// 面の参照を一つ増やして、IDXGISurface のポインタを答える。
    Hand(Id),
    /// 描画先の溜めた命令を画素にする。
    Settle(u32),
    /// 描く先のビットマップの参照を一つ持つ。
    Retain(u32),
    /// 持っていた描く先のビットマップを返す。
    Release(u32),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replied {
    /// 面の資源。
    Found(Found),
    /// 作った面の資源。
    Surface(Id),
    /// 面の装置。BGRA の旗の無い装置は無し。
    Source(Option<Id>),
    /// 語。
    Word(u32),
}

impl Ask for Wanting {
    type Reply = Replied;
}

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Surfaced {
    /// 分け合う面の資源を調べている。
    Sharing {
        /// 描画先。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// 面の資源を調べた後。
    Finding {
        /// 描画先。
        this: u32,
        /// 記述の番地。
        properties: u32,
        /// 出力先。
        out: u32,
    },
    /// 面を作った後。
    Owning {
        /// 描画先。
        this: u32,
        /// 記述の形式と点の数。
        dots: [u32; 2],
        /// 画素の幅と高さ。
        pixels: [u32; 2],
        /// 出力先。
        out: u32,
    },
    /// 出力先に答えを書く。
    Writing {
        /// 出力先。
        out: u32,
    },
    /// 描く先を替える前に、命令を画素にした後。
    Settled {
        /// 描画先。
        this: u32,
        /// 新しい描く先 (0 は無し)。
        image: u32,
    },
    /// 新しい描く先の参照を持った後。
    Retained {
        /// 描画先。
        this: u32,
        /// 新しい描く先。
        image: u32,
    },
    /// 古い描く先を返した後。
    Released,
    /// 面の装置を調べた後。
    Sourcing {
        /// 工場。
        maker: Option<u32>,
        /// IDXGISurface。
        surface: u32,
        /// 描画先の記述の番地。
        properties: u32,
        /// 出力先。
        out: u32,
    },
    /// 面の資源を調べた後の文脈作り。
    Opening {
        /// 工場。
        maker: Option<u32>,
        /// 面の装置。
        source: Id,
        /// 描画先の記述の番地。
        properties: u32,
        /// 出力先。
        out: u32,
    },
}

type Stepped = Result<Step<Wanting, Surfaced>, Halt>;

/// 番地 `this` の描画先。
fn target<'a>(surfacing: &'a mut Surfacing<'_>, this: u32) -> Result<&'a mut Target, Halt> {
    surfacing.objects.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// HRESULT `code` を答える。
const fn done(code: u32) -> Stepped {
    Ok(Step::Done(Answer::new(code)))
}

/// NULL を書いて、作れない理由の HRESULT を答える。
fn turned_down(surfacing: &mut Surfacing<'_>, out: u32, why: Refused) -> Stepped {
    let code = hresult(why)?;
    put(&mut surfacing.guest, Va::new(out), &[0])?;
    done(code)
}
