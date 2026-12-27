//! ID3DXFont の関数の一手ずつ。

pub mod create;
pub mod draw;
pub mod load;
pub mod object;
pub mod preload;

use core::marker::PhantomData;

use sake_float::Floats;
use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::creation::{self, Asked, Outcome, Passed, Returned};
use super::desc::Desc;
use super::atlas::Raster;
use super::{Font, Fonts, Held};
use crate::sprite::operation::{self as sprite_operation, Given, Method};
use crate::sprite::{Sprite, Sprites};

sake_core::cases! {
    /// ID3DXFont の、扱わない使い方。
    FontCase {
        NotFont = "ID3DXFont でないポインタ",
        ExtendedDevice = "Direct3D 9Ex の装置の D3DXCreateFont",
        NoGlyphFormat = "グリフのテクスチャの形式の無い装置の D3DXCreateFont",
        UnreadableName = "コードページで読めない名前の D3DXCreateFont",
        NoMetrics = "寸法を測っていないフォントの GetTextMetrics",
        NoFont = "GDI のフォントを作れない D3DXCreateFont",
        NoGlyph = "字の番号か画素を作れないフォントの ID3DXFont",
        NoTexture = "字のテクスチャを作れないかロックできない装置の ID3DXFont",
        LargeGlyph = "升目がテクスチャより大きい ID3DXFont の字",
        UnmeasuredRange = "0xFFFF を超える字の番号の ID3DXFont の読み込み",
        UnreadableText = "読めない文字列の ID3DXFont の読み込み",
        UnmeasuredText = "面に無い字か測っていない文字の ID3DXFont の DrawText",
        JoinedText = "字の並びを一度に描く ID3DXFont の DrawText (詰め幅のある書体か、黒い箱が送り幅をはみ出す字)",
        CrashingText = "改行の並びが字より多い ID3DXFont の DrawText (Windows は例外で落ちる)",
        UnmeasuredCharset = "測っていない文字の集合の ID3DXFont の DrawTextA",
    }
}

/// 借りる状態。
pub struct Screen<'a> {
    /// フォント。
    pub fonts: &'a mut Fonts,
    /// 自分のスプライト。
    pub sprites: &'a mut Sprites,
    /// 呼んだスレッドの計算の環境 (例外を隠していなければ `None`)。
    pub floats: Option<Floats>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub page: CodePage,
}

impl Screen<'_> {
    /// `this` のフォント。
    fn font(&mut self, this: u32) -> Result<&mut Font, Halt> {
        self.fonts.each.get_mut(&this).filter(|font| font.references != 0).ok_or(Halt::Refused(FontCase::NotFont.into()))
    }
}

/// 外へ頼むこと。
#[derive(Debug)]
pub enum Request {
    /// 装置の方法を呼ぶ。
    Call(Method),
    /// 新しいオブジェクトと GDI のフォントを作る。答えはオブジェクトの番地。
    Publish(Box<Font>),
    /// `font` のオブジェクトと GDI のフォントを消してから、装置の Release を呼ぶ。
    Close {
        /// オブジェクトの番地。
        object: u32,
        /// 消すもの。
        font: Box<Font>,
    },
    /// DC の TEXTMETRIC のバイトを読む。
    Metrics {
        /// フォント。
        font: Box<Font>,
        /// ANSI の版か。
        ansi: bool,
    },
    /// 文字を字の番号にする。答えは番号の列。
    Indices {
        /// フォント。
        held: Held,
        /// 文字。
        units: Vec<u16>,
    },
    /// 文字ごとの字の番号と送り幅、行の寸法を読む。
    Shape {
        /// フォント。
        held: Held,
        /// 文字。
        units: Vec<u16>,
    },
    /// 自分のスプライトを作り、最初の呼び出しをする。
    Sprite {
        /// フォント。
        this: u32,
        /// 作るスプライト。
        sprite: Box<Sprite>,
    },
    /// 字の画素と寸法を作る。
    Raster {
        /// フォント。
        held: Held,
        /// 字の番号。
        glyph: u16,
    },
}

/// 呼び出しの戻り。
#[derive(Debug, Default)]
pub struct Answered {
    /// 戻り値。
    pub result: u32,
    /// スタックに置いた中身か、読んだバイト列。
    pub contents: Vec<Vec<u8>>,
    /// 作った字。
    pub raster: Option<Raster>,
    /// 読んだ寸法。
    pub measures: Option<draw::Measures>,
}

impl Ask for Request {
    type Reply = Answered;
}

/// 呼び出しの後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 作る途中の装置の呼び出し。
    Making {
        /// 装置。
        device: u32,
        /// 書き戻し先。
        out: u32,
        /// 記述。
        desc: Desc,
        /// 段階。
        step: creation::Step,
    },
    /// オブジェクトを作った。番地を `out` に書く。
    Publish {
        /// 書き戻し先。
        out: u32,
    },
    /// 装置の AddRef の後で装置の番地を書く。
    GiveDevice {
        /// 装置。
        device: u32,
        /// 書き戻し先。
        out: u32,
    },
    /// 寸法のバイトを `out` に書いて TRUE。
    Metrics {
        /// 書き戻し先。
        out: u32,
    },
    /// 装置の Release の後。テクスチャを一つずつ Release する。
    Released {
        /// 残りのテクスチャ (後ろから)。
        textures: Vec<u32>,
        /// 先に Release する自分のスプライト (0 は無い)。
        sprite: u32,
    },
    /// DrawText の途中。
    Drawing {
        /// 描く仕事。
        drawing: Box<draw::Drawing>,
    },
    /// 渡されたスプライトの Draw の途中。
    Emitting {
        /// 残りの Draw。
        emission: Box<draw::Emission>,
    },
    /// 自分のスプライトの呼び出しの途中。
    Sprited {
        /// 終わった後。
        then: draw::Then,
        /// スプライトの続き。
        inner: sprite_operation::Next,
    },
    /// 字を読み込む途中。
    Loading {
        /// 仕事。
        job: load::Job,
        /// 段階。
        stage: load::Stage,
    },
}

/// 一手の結果。
pub type Stepped = Result<Step<Request, Next>, Halt>;

const fn done(value: u32) -> Stepped {
    Ok(Step::Done(Answer::new(value)))
}

/// 装置の呼び出しにする。
fn call(device: u32, asked: Asked) -> Method {
    let (object, slot, args) = match asked {
        Asked::Device { slot, args } => (device, slot, args),
        Asked::Factory { factory, slot, args } => (factory, slot, args),
    };
    let args = args
        .into_iter()
        .map(|passed| match passed {
            Passed::Value(value) => Given::Value(value),
            Passed::Room(len) => Given::Block(vec![0; len]),
            Passed::Words(words) => Given::Block(words.into_iter().flat_map(u32::to_le_bytes).collect()),
        })
        .collect();
    Method { object, slot, args, frees: None }
}

/// 戻った後。
///
/// # Errors
///
/// ゲストのメモリに書けないか、扱わない装置。
fn resume(screen: &mut Screen<'_>, next: Next, reply: &Answered) -> Stepped {
    match next {
        Next::Making { device, out, desc, step } => {
            let back = Returned { result: reply.result, contents: &reply.contents };
            match creation::next(step, &back) {
                Outcome::Call(asked, step) => Ok(Step::Ask(Request::Call(call(device, asked)), Next::Making { device, out, desc, step })),
                Outcome::Done => {
                    let font = Font { device, references: 1, desc, ..Font::default() };
                    Ok(Step::Ask(Request::Publish(Box::new(font)), Next::Publish { out }))
                }
                Outcome::Extended => Err(Halt::Refused(FontCase::ExtendedDevice.into())),
                Outcome::NoFormat => Err(Halt::Refused(FontCase::NoGlyphFormat.into())),
            }
        }
        Next::Publish { out } => {
            screen.guest.write(Va::new(out), &reply.result.to_le_bytes())?;
            done(0)
        }
        Next::GiveDevice { device, out } => {
            screen.guest.write(Va::new(out), &device.to_le_bytes())?;
            done(0)
        }
        Next::Metrics { out } => {
            let bytes = reply.contents.first().ok_or(Halt::Refused(FontCase::NoMetrics.into()))?;
            screen.guest.write(Va::new(out), bytes)?;
            done(1)
        }
        Next::Released { textures, sprite } => draw::released(screen, textures, sprite),
        Next::Drawing { drawing } => draw::resume(screen, *drawing, reply),
        Next::Emitting { emission } => draw::drawn(*emission, reply),
        Next::Sprited { then, inner } => draw::sprited(screen, then, inner, reply),
        Next::Loading { job, stage } => load::resume(screen, job, stage, reply),
    }
}

/// 記述を読んで、装置の呼び出しを始める。
fn make(device: u32, out: Va, desc: Desc) -> Stepped {
    let (asked, step) = creation::first();
    Ok(Step::Ask(Request::Call(call(device, asked)), Next::Making { device, out: out.get(), desc: desc.kept(), step }))
}

/// 一つの関数。
pub trait Function {
    /// 引数の組。
    type Args: PortableArgs;

    /// 一手目。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Stepped;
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
        F::begin(&mut screen, args)
    }

    fn resume(mut screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        resume(&mut screen, next, &reply)
    }
}
