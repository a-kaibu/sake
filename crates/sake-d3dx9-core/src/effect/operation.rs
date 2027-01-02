//! D3DXCreateEffect と ID3DXEffect の方法。装置の方法は一つずつ頼む。

mod held;
pub use held::Kept;
mod addressed;
pub mod block;
pub mod clone;
pub mod manager;
pub mod objects;
pub mod parameters;
pub mod queries;
pub mod run;
pub mod saving;
pub mod script;
pub mod validate;
pub mod values;

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::image;
use super::parse::{self, Refusal};
use super::values::Sort;
use super::written;
use super::{Effect, Effects};
use crate::sprite::operation::{Answered, INVALIDCALL, Method};
use script::Popped;

/// D3DXFX_NOT_CLONEABLE。
const NOT_CLONEABLE: u32 = 1 << 11;

/// ハンドルの代わりに渡す名前の長さの上限。
pub(crate) const LONGEST: usize = 1 << 16;

sake_core::cases! {
    /// ID3DXEffect の、扱わない使い方。
    EffectCase {
        NotEffect = "ID3DXEffect でないポインタ",
        SourceText = "コンパイル済みでない効果 (効果の文のコンパイル)",
        BrokenEffect = "壊れた、または大きすぎる効果",
        CreateArguments = "定義の列・取り込みの口・旗・共有の置き場、または NULL の引数を持つ D3DXCreateEffect",
        UnmeasuredHandle = "測っていないハンドル (別の種類のもの、見つからない名前)",
        UnmeasuredName = "NULL の名前か長すぎる名前",
        UnmeasuredArgument = "NULL の答えの場所、配列の欄、一番上の要素など、測っていない引数",
        ComputedShader = "式で決まるシェーダーを持つパスの問い合わせ",
        DeviceFailed = "装置がシェーダーか状態のブロックを作れない効果",
        BeginFlags = "測っていないフラグの ID3DXEffect::Begin",
        UnmeasuredState = "測っていない状態かシェーダーを持つパスの適用",
        RawObject = "SetRawValue で書いたオブジェクトの引数を使う呼び出し (実機は落ちる)",
    }
}

pub(crate) fn refused(case: EffectCase) -> Halt {
    Halt::Refused(case.into())
}

/// 借りる状態。
pub struct Screen<'a> {
    /// 効果。
    pub effects: &'a mut Effects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Screen<'_> {
    /// `this` の効果。
    pub(crate) fn effect(&mut self, this: ComObject) -> Result<&mut Effect, Halt> {
        self.effects.each.get_mut(&this.0).filter(|effect| effect.references != 0).ok_or(refused(EffectCase::NotEffect))
    }
}

/// 新しい効果。
#[derive(Debug)]
pub struct Created {
    /// 中身 (ブロックとハンドルの番地は置く側が入れる)。
    pub effect: Effect,
    /// ブロックに置く中身。
    pub block: Vec<u8>,
    /// ハンドルの番地の数。
    pub handles: u32,
    /// 複製の元から引き継ぐ値の語。
    pub inherited: Vec<image::Inherited>,
}

/// 忘れた効果の持っていたもの。
#[derive(Clone, Debug)]
pub struct Gone {
    /// 返すブロック。
    pub block: u32,
    /// 返すハンドルのブロック。
    pub handles: u32,
    /// 返す文字列の写し。
    pub copies: Vec<u32>,
}

/// 外へ頼むこと。
#[derive(Debug)]
pub enum Request {
    /// 新しいオブジェクトを作って、その最初の呼び出しをする。
    Create(Box<Created>),
    /// 方法を呼ぶ。
    Call(Method),
    /// 効果の持っていたものを返してから、方法を呼ぶ。
    Last(Method, Gone),
    /// 文字列の写しを置いて、値の語にする。
    Keep(Copied),
}

/// 写しを置く文字列。
#[derive(Debug)]
pub struct Copied {
    /// 効果。
    pub effect: u32,
    /// 値の語の場所。
    pub at: u32,
    /// NUL を除く中身。
    pub text: Vec<u8>,
}

impl Ask for Request {
    type Reply = Answered;
}

/// 呼び出しの後の続き。
#[derive(Clone, Debug, Save)]
pub struct Next {
    /// 効果 (0 は最後に作ったもの)。
    pub effect: u32,
    /// 終わったら効果の番地を書く場所 (0 は書かない)。
    pub publish: u32,
    /// 関数の答え。
    pub answer: u32,
    /// 戻りで番地を受け取るもの。
    pub made: Option<script::Made>,
}

/// 一手の結果。
pub type Stepped = Result<Step<Request, Next>, Halt>;

/// 答えるか、並べた呼び出しを始める。
#[derive(Debug)]
pub enum Begun {
    /// 呼び出しなしで答える。
    Answer(u32),
    /// `effect` に並べたものを呼んでから `answer` を答える。
    Run {
        /// 効果。
        effect: u32,
        /// 答え。
        answer: u32,
    },
    /// 文字列の写しを置いて、S_OK を答える。
    Keep(Copied),
}

/// 一つの方法。
pub trait Function {
    /// 引数の組。
    type Args: PortableArgs;

    /// 答える。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Result<Begun, Halt>;
}

/// 次の呼び出しを頼むか、答える。
fn advance(screen: &mut Screen<'_>, next: Next) -> Stepped {
    let address = if next.effect == 0 { screen.effects.newest } else { next.effect };
    let answer = validate::settle(screen, ComObject(address))?.absent(Absent::Unset, next.answer);
    let next = Next { effect: address, answer, ..next };
    if let Some(copied) = script::copy(screen.effects, address) {
        return Ok(Step::Ask(Request::Keep(copied), Next { made: None, ..next }));
    }
    Ok(match script::pop(screen.effects, address) {
        Some(Popped { method, made, gone: Some(gone) }) => Step::Ask(Request::Last(method, gone), Next { made, ..next }),
        Some(Popped { method, made, gone: None }) => Step::Ask(Request::Call(method), Next { made, ..next }),
        None => {
            if next.publish != 0 {
                screen.guest.write(Va::new(next.publish), &address.to_le_bytes())?;
            }
            Step::Done(Answer::new(manager::concluded(screen.effects, ComObject(address), next.answer)))
        }
    })
}

/// 装置の呼び出しが戻った後。
fn resumed(mut screen: Screen<'_>, next: Next, reply: &Answered) -> Stepped {
    script::returned(screen.effects, &next, reply)?;
    advance(&mut screen, next)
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
            Begun::Run { effect, answer } => advance(&mut screen, Next { effect, publish: 0, answer, made: None }),
            Begun::Keep(copied) => {
                let next = Next { effect: copied.effect, publish: 0, answer: 0, made: None };
                Ok(Step::Ask(Request::Keep(copied), next))
            }
        }
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        resumed(screen, next, &reply)
    }
}

/// D3DXCreateEffect。
pub struct Create;

impl Operation for Create {
    type Args = (ComObject, Va, DataLength, Va, Va, Flags, Va, Va, Va);
    type State<'a> = Screen<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut screen: Screen<'_>, (device, data, DataLength(length), defines, include, Flags(flags), pool, out, errors): Self::Args) -> Stepped {
        if device.0 == 0 || data.get() == 0 || length == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let cloning = match flags {
            0 => Some(clone::Cloning::Allowed),
            NOT_CLONEABLE => Some(clone::Cloning::Forbidden),
            _ => None,
        };
        let Some(cloning) = cloning else { return Err(refused(EffectCase::CreateArguments)) };
        if defines.get() != 0 || include.get() != 0 || pool.get() != 0 || out.get() == 0 {
            return Err(refused(EffectCase::CreateArguments));
        }
        screen.guest.write(out, &[0; 4])?;
        if errors.get() != 0 {
            screen.guest.write(errors, &[0; 4])?;
        }
        let mut bytes = vec![0; sake_num::host_len(length)];
        screen.guest.read_into(data, &mut bytes)?;
        let table = parse::parse(&bytes).map_err(|refusal| {
            refused(match refusal {
                Refusal::Source => EffectCase::SourceText,
                Refusal::Broken => EffectCase::BrokenEffect,
            })
        })?;
        let (block, offsets) = image::build(&table).ok_or(refused(EffectCase::BrokenEffect))?;
        let handles = table.items().ok_or(refused(EffectCase::BrokenEffect))?;
        let script = script::created(&table.creation).ok_or(refused(EffectCase::BrokenEffect))?;
        let created = vec![0; table.shaders.len()];
        let effect = Effect { overwritten: sake_ordered::BTreeSet::new(), table, block: 0, image: offsets, handles: 0, device: device.0, references: 1, validation: None, probe: None, declared: None, coverage: BTreeMap::new(), cloning, blocks: BTreeMap::new(), created, script, values: written::Values::default(), technique: 0, copies: BTreeMap::new(), run: run::Run::default(), parameter_blocks: Vec::new(), manager: 0 };
        let created = Created { effect, block, handles, inherited: Vec::new() };
        Ok(Step::Ask(Request::Create(Box::new(created)), Next { effect: 0, publish: out.get(), answer: 0, made: None }))
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        resumed(screen, next, &reply)
    }
}

/// ID3DXEffect::AddRef。
pub struct AddRef;

impl Function for AddRef {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        effect.references = effect.references.saturating_add(1);
        Ok(Begun::Answer(effect.references))
    }
}

/// ID3DXEffect::Release。
pub struct Release;

impl Function for Release {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        effect.references = effect.references.saturating_sub(1);
        let left = effect.references;
        if left != 0 {
            return Ok(Begun::Answer(left));
        }
        let saving::Dropped { state, mut probe } = saving::dropped(&effect.blocks);
        let mut before = block::released(effect);
        before.extend(state);
        probe.extend((effect.manager != 0).then_some(script::Item::Unhold(effect.manager)));
        effect.script = script::released(effect.created.len(), &effect.held_objects(), script::Around { before, after: probe }).ok_or(refused(EffectCase::BrokenEffect))?;
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}
