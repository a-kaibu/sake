//! 新しい COM のオブジェクトを作る関数: 区画を頼んでから、表に本体を入れる。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::objects::{Kind, Object, Table};
use crate::view::MaterialVersion;

pub mod device;
pub mod buffers;
pub mod direct3d;
pub mod direct_draw;
pub mod draw;
pub mod face;
pub mod lending;

/// 区画を作るインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewFace {
    /// 新しい面の本体の、この版のインターフェイス。
    Surface(crate::faces::SurfaceVersion),
    /// 新しい DirectDraw の本体の、この版のインターフェイス。
    Draw(crate::faces::DrawVersion),
    /// IDirect3DDevice7。
    Device7,
    /// IDirect3DDevice・2・3。
    Device(crate::devices::DeviceFace),
    /// 頂点バッファのインターフェイス。
    VertexBuffer(crate::held::VertexBufferVersion),
    /// IDirect3DExecuteBuffer。
    ExecuteBuffer,
    /// IDirect3DViewport3。
    Viewport,
    /// IDirect3DMaterial・2・3。
    Material(MaterialVersion),
    /// IDirect3DLight。
    Light,
    /// IDirectDrawClipper。
    Clipper,
    /// IDirectDrawPalette。
    Palette,
    /// 既にある本体の、版ごとのインターフェイス。
    Of(face::Face),
}

/// 区画を一つ作る頼み。答えは区画の番地。
#[derive(Debug, PartialEq, Eq)]
pub struct Make(pub NewFace);

impl Ask for Make {
    type Reply = u32;
}

/// 区画を頼む前の手の結果。
#[derive(Debug)]
pub enum Plan<P> {
    /// 作らずに、この値を返す。
    Done(u32),
    /// 区画を作り、`P` から続ける。
    Make(NewFace, P),
}

/// 新しいオブジェクトを作る関数の、区画を頼む前と後の手。
pub trait Creating {
    /// 引数の組。
    type Args: PortableArgs;
    /// 区画を待つ間に持つもの。
    type Pending: Save + Clone + Debug + 'static;

    /// 引数を確かめる。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Self::Pending>, Halt>;

    /// 番地 `at` の区画ができた後、本体を入れて戻り値を返す。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn finish(state: Surfaces<'_>, pending: Self::Pending, at: u32) -> Result<u32, Halt>;
}

/// [`Creating`] を [`Operation`] にする。
pub struct Create<T>(PhantomData<T>);

impl<T: Creating> Operation for Create<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Make;
    type Next = T::Pending;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Make, T::Pending>, Halt> {
        Ok(match T::plan(state, args)? {
            Plan::Done(value) => Step::Done(Answer::new(value)),
            Plan::Make(face, pending) => Step::Ask(Make(face), pending),
        })
    }

    fn resume(state: Surfaces<'_>, pending: T::Pending, at: u32) -> Result<Step<Make, T::Pending>, Halt> {
        Ok(Step::Done(Answer::new(T::finish(state, pending, at)?)))
    }
}

impl Table {
    /// 区画 `at` に、参照 1 の本体 `kind` を入れる。
    pub(crate) fn insert(&mut self, at: u32, kind: Kind) {
        let serial = self.made;
        self.made = serial.saturating_add(1);
        self.objects.insert(at, Object { refs: 1, kind, serial });
    }
}
