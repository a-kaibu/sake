//! D3DXCreateEffect と ID3DXEffect の方法。装置の方法は一つずつ頼む。

pub mod objects;
pub mod queries;
pub mod script;
pub mod values;

use core::marker::PhantomData;

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::image;
use super::parse::{self, Refusal};
use super::values::Sort;
use super::{Effect, Effects};
use crate::sprite::operation::{Answered, INVALIDCALL, Method};
use script::Popped;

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
        DeviceFailed = "装置がシェーダーを作れない効果",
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

impl Effect {
    /// 持っているテクスチャ (引数の順)。
    fn textures(&self) -> Vec<u32> {
        let mut held = Vec::new();
        for (index, parameter) in (0..).zip(&self.table.parameters) {
            if self.table.sort(index) == Sort::Texture {
                held.extend(self.values.get(sake_num::host_len(parameter.at)).copied().filter(|object| *object != 0));
            }
        }
        held
    }
}

impl Effect {
    /// 値の語 `at` に写しの番地 `address` を置き、前の写しの番地を返す。
    ///
    /// @test(effect::tests::a_new_copy_hands_back_the_old_one)
    pub fn keep_copy(&mut self, Kept { at, address }: Kept) -> Option<u32> {
        if let Some(value) = self.values.get_mut(sake_num::host_len(at)) {
            *value = address;
        }
        self.copies.insert(at, address)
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

/// 置いた写し。
#[derive(Clone, Copy, Debug)]
pub struct Kept {
    /// 値の語の場所。
    pub at: u32,
    /// 写しの番地。
    pub address: u32,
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
    /// 戻りで番地を受け取るシェーダーの番号。
    pub made: Option<u32>,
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
    let next = Next { effect: address, ..next };
    Ok(match script::pop(screen.effects, address) {
        Some(Popped { method, made, gone: Some(gone) }) => Step::Ask(Request::Last(method, gone), Next { made, ..next }),
        Some(Popped { method, made, gone: None }) => Step::Ask(Request::Call(method), Next { made, ..next }),
        None => {
            if next.publish != 0 {
                screen.guest.write(Va::new(next.publish), &address.to_le_bytes())?;
            }
            Step::Done(Answer::new(next.answer))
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
        if defines.get() != 0 || include.get() != 0 || flags != 0 || pool.get() != 0 || out.get() == 0 {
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
        let script = script::created(table.shaders.len()).ok_or(refused(EffectCase::BrokenEffect))?;
        let created = vec![0; table.shaders.len()];
        let effect = Effect { table, block: 0, image: offsets, handles: 0, device: device.0, references: 1, created, script, values: Vec::new(), technique: 0, copies: BTreeMap::new() };
        let created = Created { effect, block, handles };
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
        effect.script = script::released(effect.created.len(), &effect.textures()).ok_or(refused(EffectCase::BrokenEffect))?;
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}
