//! 検査の窓口を作る関数と、一命令ずつ渡して誤りを報告の関数で受ける方法。

use core::marker::PhantomData;

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, Number, Param};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Origin, Report, Reporter, Validator};
use crate::d3d9::calling::{Calling, kind_mut, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::Kind;
use crate::d3d9::sizes::dword_bytes;

#[cfg(test)]
mod tests;

/// 読む命令の語の数の限り (コメントの長さの限りと、その語)。
const MOST_WORDS: u32 = 0x8000;

/// 参照 1 の新しい IDirect3DShaderValidator9 を作る頼み。答えはその番地。
pub struct NewValidator;

impl Ask for NewValidator {
    type Reply = u32;
}

/// まだ呼んでいない報告と、呼び終えた後の答え。
#[derive(Clone, Debug, Save)]
pub struct Telling {
    /// 報告の関数と値。
    reporter: Reporter,
    /// 残りの報告。次に呼ぶものが最後。
    rest: Vec<Report>,
    /// 呼び終えた後の答え。
    value: u32,
}

impl Telling {
    /// 残りの次の報告を報告の関数へ渡す。残りが無いか関数が NULL なら答える。
    fn next(mut self) -> Step<Invoke, Self> {
        let Some(report) = self.rest.pop().filter(|_| self.reporter.report != 0) else {
            return Step::Done(Answer::new(self.value));
        };
        let mut text = report.text.into_bytes();
        text.push(0);
        let args = vec![Argument::Value(report.place.file), Argument::Value(report.place.line), Argument::Value(report.flags), Argument::Value(report.id), Argument::Block(text), Argument::Value(self.reporter.context)];
        Step::Ask(Invoke { target: self.reporter.report, args }, self)
    }
}

/// 番地 `this` の検査器。
fn validator<'a>(state: &'a mut Calling<'_>, this: u32) -> Result<&'a mut Validator, Halt> {
    let Kind::Validator(validator) = kind_mut(state.objects, this)? else {
        return Err(refused(D3d9Case::NotValidator));
    };
    Ok(validator)
}

/// 検査の一段 `step` の後に呼ぶ報告。
fn told(validator: &mut Validator, step: impl FnOnce(&mut Validator) -> Option<super::Answer>) -> Result<Telling, Halt> {
    let (mut reports, value) = step(validator).ok_or_else(|| refused(D3d9Case::ShaderRule))?;
    reports.reverse();
    Ok(Telling { reporter: validator.reporter(), rest: reports, value })
}

/// 検査器の一つの方法の、引数の読み方と一段。
pub trait Stage {
    /// 引数の組。
    type Args: PortableArgs;

    /// 一段を行い、呼ぶ報告と答えを返す。
    ///
    /// # Errors
    /// 答えずに止まる訳。
    fn run(state: Calling<'_>, args: Self::Args) -> Result<Telling, Halt>;
}

/// [`Stage`] の表の行。報告を順に呼んでから答える。
pub struct Told<S>(PhantomData<S>);

impl<S: Stage> Operation for Told<S> {
    type Args = S::Args;
    type State<'a> = Calling<'a>;
    type Ask = Invoke;
    type Next = Telling;

    fn start(state: Calling<'_>, args: S::Args) -> Result<Step<Invoke, Telling>, Halt> {
        Ok(S::run(state, args)?.next())
    }

    /// 次の報告を呼ぶ。報告の関数の戻り値は答えを変えない。
    ///
    /// # 契約
    /// - 後: 残りの次の報告を呼び、無ければ答える @test(tests::reports_reach_the_function_in_order)
    fn resume(_: Calling<'_>, telling: Telling, _: Returned) -> Result<Step<Invoke, Telling>, Halt> {
        Ok(telling.next())
    }
}

/// Direct3DShaderValidatorCreate9。
pub struct CreateValidator;

impl Operation for CreateValidator {
    type Args = ();
    type State<'a> = Calling<'a>;
    type Ask = NewValidator;
    type Next = ();

    /// # 契約
    /// - 後: 新しい検査器を頼む @test(tests::reports_reach_the_function_in_order)
    fn start(_: Calling<'_>, (): ()) -> Result<Step<NewValidator, ()>, Halt> {
        Ok(Step::Ask(NewValidator, ()))
    }

    /// # 契約
    /// - 後: 作った番地を返す @test(tests::reports_reach_the_function_in_order)
    fn resume(_: Calling<'_>, (): (), made: u32) -> Result<Step<NewValidator, ()>, Halt> {
        Ok(Step::Done(Answer::new(made)))
    }
}

/// IDirect3DShaderValidator9::Begin。旗 (最後の引数) は答えを変えない。
pub struct Begin;

impl Stage for Begin {
    type Args = (ComObject, Va, Param, Flags);

    /// # 契約
    /// - 拒む: IDirect3DShaderValidator9 でないか、シェーダーの途中なら止まる
    /// - 後: 報告の関数と値を覚えて [`Validator::begin`] の報告と答え @test(tests::reports_reach_the_function_in_order)
    /// - 失敗: 変えうる objects — 報告の関数を覚えた後で止まる
    fn run(mut state: Calling<'_>, (this, report, context, _flags): Self::Args) -> Result<Telling, Halt> {
        told(validator(&mut state, this.0)?, |validator| {
            validator.report_to(Reporter { report: report.get(), context: context.0 });
            validator.begin()
        })
    }
}

/// IDirect3DShaderValidator9::Instruction。
pub struct Instruction;

impl Stage for Instruction {
    type Args = (ComObject, Va, Number, Va, DataLength);

    /// # 契約
    /// - 拒む: IDirect3DShaderValidator9 でない、読めない語、規則も誤りも測っていない命令なら止まる
    /// - 後: [`Validator::instruction`] の報告と答え @test(tests::reports_reach_the_function_in_order)
    /// - 失敗: 変えうる objects — 命令を覚えた後で止まる
    fn run(mut state: Calling<'_>, (this, file, line, from, count): Self::Args) -> Result<Telling, Halt> {
        let length = host_len(dword_bytes(count.0.min(MOST_WORDS)));
        let bytes = state.guest.read_vec(from, length).map_err(|_| refused(D3d9Case::UnreadableArgs))?;
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
        told(validator(&mut state, this.0)?, |validator| validator.instruction(Origin { file: file.get(), line: line.0 }, &words))
    }
}

/// IDirect3DShaderValidator9::End。
pub struct End;

impl Stage for End {
    type Args = (ComObject,);

    /// # 契約
    /// - 拒む: IDirect3DShaderValidator9 でないか、測っていない終わり方なら止まる
    /// - 後: [`Validator::end`] の報告と答え @test(tests::reports_reach_the_function_in_order)
    fn run(mut state: Calling<'_>, (this,): Self::Args) -> Result<Telling, Halt> {
        told(validator(&mut state, this.0)?, Validator::end)
    }
}
