//! ID3DXFont の関数の一手ずつ。

pub mod object;

use core::marker::PhantomData;

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::creation::{self, Asked, Outcome, Passed, Returned};
use super::desc::{self, ANSI_BYTES, Desc, WIDE_BYTES};
use super::{Font, Fonts};
use crate::sprite::operation::{Given, INVALIDCALL, Method};

/// ANSI の名前を読むバイト数の上限。
const NAME_LIMIT: usize = 0x1_0000;

sake_core::cases! {
    /// ID3DXFont の、扱わない使い方。
    FontCase {
        NotFont = "ID3DXFont でないポインタ",
        ExtendedDevice = "Direct3D 9Ex の装置の D3DXCreateFont",
        NoGlyphFormat = "グリフのテクスチャの形式の無い装置の D3DXCreateFont",
        UnreadableName = "コードページで読めない名前の D3DXCreateFont",
        NoMetrics = "寸法を測っていないフォントの GetTextMetrics",
        NoFont = "GDI のフォントを作れない D3DXCreateFont",
    }
}

/// 借りる状態。
pub struct Screen<'a> {
    /// フォント。
    pub fonts: &'a mut Fonts,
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
}

/// 呼び出しの戻り。
pub type Answered = crate::sprite::operation::Answered;

impl Ask for Request {
    type Reply = Answered;
}

/// 呼び出しの後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 作る途中の装置の呼び出し。
    #[save(1)]
    Making {
        /// 装置。
        #[save(1)]
        device: u32,
        /// 書き戻し先。
        #[save(2)]
        out: u32,
        /// 記述。
        #[save(3)]
        desc: Desc,
        /// 段階。
        #[save(4)]
        step: creation::Step,
    },
    /// オブジェクトを作った。番地を `out` に書く。
    #[save(2)]
    Publish {
        /// 書き戻し先。
        #[save(1)]
        out: u32,
    },
    /// 装置の AddRef の後で装置の番地を書く。
    #[save(3)]
    GiveDevice {
        /// 装置。
        #[save(1)]
        device: u32,
        /// 書き戻し先。
        #[save(2)]
        out: u32,
    },
    /// 寸法のバイトを `out` に書いて TRUE。
    #[save(4)]
    Metrics {
        /// 書き戻し先。
        #[save(1)]
        out: u32,
    },
    /// 装置の Release の後。
    #[save(5)]
    Released,
}

/// 一手の結果。
pub type Stepped = Result<Step<Request, Next>, Halt>;

fn done(value: u32) -> Stepped {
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
                    let font = Font { device, references: 1, desc, dc: 0, handle: 0 };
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
        Next::Released => done(0),
    }
}

/// 記述を読んで、装置の呼び出しを始める。
fn make(device: u32, out: Va, desc: Desc) -> Stepped {
    let (asked, step) = creation::first();
    Ok(Step::Ask(Request::Call(call(device, asked)), Next::Making { device, out: out.get(), desc: desc.kept(), step }))
}

/// 引数の記述。
type Numbers = (Number, Number, Number, Number, Bool32, Number, Number, Number, Number);

/// D3DXCreateFont の引数の記述。名前は後で入れる。
fn described((height, width, weight, mips, italic, charset, precision, quality, pitch): Numbers) -> Desc {
    let low = |value: Number| value.0.to_le_bytes()[0];
    Desc { height: height.0, width: width.0, weight: weight.0, mips: mips.0, italic: u32::from(italic.0), kinds: [low(charset), low(precision), low(quality), low(pitch)], face: [0; desc::FACE_UNITS] }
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

/// CreateFont の引数: 装置、数の 9 つ、名前、書き戻し先。
type Full = (ComObject, Number, Number, Number, Number, Bool32, Number, Number, Number, Number, Va, Va);

/// D3DXCreateFontW。
pub struct CreateW;

impl Function for CreateW {
    type Args = Full;

    fn begin(screen: &mut Screen<'_>, (device, height, width, weight, mips, italic, charset, precision, quality, pitch, name, out): Full) -> Stepped {
        if device.0 == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let mut desc = described((height, width, weight, mips, italic, charset, precision, quality, pitch));
        if name.get() != 0 {
            let units = screen.guest.wide_string(name, NAME_LIMIT)?.ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
            desc.face = desc::face_of(&units);
        }
        make(device.0, out, desc)
    }
}

/// D3DXCreateFontA。
pub struct CreateA;

impl Function for CreateA {
    type Args = Full;

    fn begin(screen: &mut Screen<'_>, (device, height, width, weight, mips, italic, charset, precision, quality, pitch, name, out): Full) -> Stepped {
        if device.0 == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let mut desc = described((height, width, weight, mips, italic, charset, precision, quality, pitch));
        if name.get() != 0 {
            let bytes = screen.guest.c_string(name, NAME_LIMIT)?.ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
            desc.face = desc::face_of_ansi(&bytes, screen.page).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        }
        make(device.0, out, desc)
    }
}

/// D3DXCreateFontIndirectW。
pub struct CreateIndirectW;

impl Function for CreateIndirectW {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (device, at, out): Self::Args) -> Stepped {
        if device.0 == 0 || at.get() == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let bytes: [u8; WIDE_BYTES] = screen.guest.read(at)?;
        let desc = Desc::from_wide(&bytes).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        make(device.0, out, desc)
    }
}

/// D3DXCreateFontIndirectA。
pub struct CreateIndirectA;

impl Function for CreateIndirectA {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (device, at, out): Self::Args) -> Stepped {
        if device.0 == 0 || at.get() == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let bytes: [u8; ANSI_BYTES] = screen.guest.read(at)?;
        let desc = Desc::from_ansi(&bytes, screen.page).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        make(device.0, out, desc)
    }
}
