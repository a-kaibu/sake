//! ID3DXSprite の関数。呼ぶものをスプライトに並べ、一つずつ装置に頼む。

pub mod drawing;
pub mod object;
pub mod script;

use core::marker::PhantomData;

use sake_float::Floats;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calls::After;
use super::{Sprite, Sprites};

/// D3DERR_INVALIDCALL。
pub const INVALIDCALL: u32 = 0x8876_086C;

sake_core::cases! {
    /// ID3DXSprite の、扱わない使い方。
    SpriteCase {
        NotSprite = "ID3DXSprite でないポインタ",
        UnmaskedFloats = "隠していない浮動小数点の例外の ID3DXSprite",
    }
}

/// 借りる状態。
pub struct Screen<'a> {
    /// スプライト。
    pub sprites: &'a mut Sprites,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッドの計算の環境 (例外を隠していなければ `None`)。
    pub floats: Option<Floats>,
}

impl Screen<'_> {
    /// `this` のスプライト。
    fn sprite(&mut self, this: u32) -> Result<&mut Sprite, Halt> {
        self.sprites.each.get_mut(&this).filter(|sprite| sprite.references != 0).ok_or(Halt::Refused(SpriteCase::NotSprite.into()))
    }

    /// 計算の環境。
    fn floats(&self) -> Result<Floats, Halt> {
        self.floats.ok_or(Halt::Refused(SpriteCase::UnmaskedFloats.into()))
    }
}

/// 装置の方法の呼び出し一つ。
#[derive(Debug)]
pub struct Method {
    /// 相手のオブジェクト。
    pub object: u32,
    /// 仮想関数の表の欄。
    pub slot: u32,
    /// 引数 (相手を除く)。
    pub args: Vec<Given>,
    /// 呼ぶ前に区画を空けるオブジェクト。
    pub frees: Option<u32>,
}

/// 渡す引数。
#[derive(Debug)]
pub enum Given {
    /// 値。
    Value(u32),
    /// スタックに置く中身。
    Block(Vec<u8>),
}

/// 外へ頼むこと。
#[derive(Debug)]
pub enum Request {
    /// 新しいオブジェクトを作って、その最初の呼び出しをする。
    Create(Box<Sprite>),
    /// 方法を呼ぶ。
    Call(Method),
}

/// 呼び出しの戻り。
#[derive(Debug)]
pub struct Answered {
    /// 戻り値。
    pub result: u32,
    /// スタックに置いた中身を、置いた順に読み戻したもの。
    pub contents: Vec<Vec<u8>>,
}

impl Ask for Request {
    type Reply = Answered;
}

/// 呼び出しの後の続き。
#[derive(Clone, Debug, Save)]
pub struct Next {
    /// スプライト (0 は最後に作ったもの)。
    #[save(1)]
    pub sprite: u32,
    /// 戻った後にすること。
    #[save(2)]
    pub after: After,
    /// 関数の答え。
    #[save(3)]
    pub answer: u32,
}

/// 一手の結果。
pub type Stepped = Result<Step<Request, Next>, Halt>;

/// 答えるか、並べた呼び出しを始める。
#[derive(Clone, Copy, Debug)]
pub enum Begun {
    /// 呼び出しなしで答える。
    Answer(u32),
    /// `sprite` に並べたものを呼んでから `answer` を答える。
    Run {
        /// スプライト。
        sprite: u32,
        /// 答え。
        answer: u32,
    },
}

/// 一つの関数。
pub trait Function {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼び出しを並べる。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Result<Begun, Halt>;
}

/// [`Function`] の一手ずつ。
#[derive(Debug)]
pub struct Scripted<F>(PhantomData<F>);

impl<F: Function> Operation for Scripted<F> {
    type Args = F::Args;
    type State<'a> = Screen<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut screen: Screen<'_>, args: F::Args) -> Stepped {
        match F::begin(&mut screen, args)? {
            Begun::Answer(value) => Ok(Step::Done(Answer::new(value))),
            Begun::Run { sprite, answer } => Ok(script::advance(screen.sprites, script::Turn { sprite, answer })),
        }
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        script::resume(screen, next, &reply)
    }
}
