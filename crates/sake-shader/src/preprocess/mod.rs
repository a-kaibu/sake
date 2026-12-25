//! D3DPreprocess の中身: 高水準シェーダー言語の前処理。

mod condition;
mod directive;
mod expand;
mod lexer;
mod macros;
mod number;
mod pragma;
mod print;
#[cfg(kani)]
mod proofs;
mod scan;
mod state;
mod token;

use sake_save::Save;
use std::rc::Rc;

use self::lexer::Blame;
use self::state::{Macro, Part, State, Stop};
use self::token::{Join, Kind, Place, Text, Token};

pub use self::state::Request;
pub use self::token::sealed;

/// 前処理が答えを決められない入力。sake は d3dcompiler の扱わない使い方にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 32 より深く重なった、引数の中の #if の前処理 (Windows はスタックを使い切って落ちる)
    DeepDirective,
    /// 4096 より深く重なったマクロの引数の前処理 (Windows はスタックを使い切って落ちる)
    DeepMacro,
    /// 終わらないか、答えがメモリに収まらないマクロの展開の前処理 (Windows は止まらないか、メモリを使い切る)
    EndlessMacro,
    /// 引数を集めている途中のマクロを、その引数の中で変える前処理 (Windows は放したメモリを読む)
    RedefinedCall,
    /// 終わりの引用符の無いままソースの終わりに着く文字列の前処理 (Windows はソースの後ろのバイトを読む)
    TornString,
}

/// 何も指さない字句。
const NOTHING: Token = Token {
    kind: Kind::Mark,
    text: Text { source: 0, start: 0, end: 0 },
    place: Place::point(token::Name::FIRST, 1, 1),
    join: Join::Tight,
    bare: false,
};

/// 前処理の入力。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Input {
    /// ソース。[`sealed`] で作る。
    #[save(1)]
    pub source: Rc<[u8]>,
    /// ソースの名前。
    #[save(2)]
    pub name: Vec<u8>,
    /// 呼び出し側の決めたマクロの名前と値。
    #[save(3)]
    pub defines: Vec<(Vec<u8>, Vec<u8>)>,
    /// 取り込みを頼めるか。
    #[save(4)]
    pub handler: bool,
}

/// 前処理の答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Verdict {
    /// 取り込むソースが要る。
    #[save(1)]
    Open(#[save(1)] Request),
    /// 済んだ。答えの文。
    #[save(2)]
    Done(#[save(1)] Vec<u8>),
    /// 呼び出し側のマクロに誤りがある。
    #[save(3)]
    Defines,
    /// 誤りで止まった (E_FAIL)。
    #[save(4)]
    Failed,
    /// 引数の誤りで止まった (E_INVALIDARG)。
    #[save(5)]
    Invalid,
    /// 答えの行が長すぎて止まった (ERROR_INSUFFICIENT_BUFFER)。
    #[save(6)]
    Long,
}

/// 前処理の答えと、残したもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Outcome {
    /// 答え。
    #[save(1)]
    pub verdict: Verdict,
    /// 誤りの文。
    #[save(2)]
    pub errors: Vec<u8>,
    /// 閉じるソースの、開いた順の番号。閉じる順に並ぶ。
    #[save(3)]
    pub closed: Vec<usize>,
}

/// 入力 `input` を、取り込んだソース `given` を使って前処理する。
///
/// # 契約
/// - 拒む: Windows の答えの決まらない入力なら [`Refusal`]
/// - 後: 答えは入力だけで決まる。取り込みが足りなければ [`Verdict::Open`] で終わり、足して初めからやり直す @test(sake::guests d3dpremix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 入力はどの値でも
pub fn run(input: &Input, given: &[Option<Rc<[u8]>>]) -> Result<Outcome, Refusal> {
    let mut state = State::new(Rc::clone(&input.source), &input.name, given.to_vec(), input.handler);
    let verdict = match process(&mut state, &input.defines) {
        Ok(verdict) => verdict,
        Err(Stop::Open(request)) => Verdict::Open(request),
        Err(Stop::Failed) => Verdict::Failed,
        Err(Stop::Invalid) => Verdict::Invalid,
        Err(Stop::Long) => Verdict::Long,
        Err(Stop::Refused(case)) => return Err(case),
    };
    if !matches!(verdict, Verdict::Open(_)) {
        state.closed.extend(state.included.iter().rev().filter_map(|file| file.opened));
    }
    Ok(Outcome { verdict, errors: state.errors, closed: state.closed })
}

/// マクロ `defines` を決めてから、ソースを終わりまで読む。
///
/// # 契約
/// - 拒む: 続けられなければ [`Stop`]
/// - 後: マクロの字句に誤りがあれば、ソースは読まない @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 途中で止まる
///
/// 篩型で絞らない: マクロはどの値でも
#[flux_rs::spec(fn(&mut State, &[(Vec<u8>, Vec<u8>)]) -> Result<Verdict, Stop>)]
fn process(state: &mut State, defines: &[(Vec<u8>, Vec<u8>)]) -> Result<Verdict, Stop> {
    let mut flawed = false;
    for (name, value) in defines {
        let nameless = state.sources.name(b"");
        let cut = state.cut(value, Blame::Point, nameless);
        flawed |= cut.flawed;
        let body = cut.tokens.into_iter().map(|token| Part { token, parameter: None }).collect();
        state.insert(name.clone(), Macro { parameters: None, body }, cut.end)?;
    }
    if flawed {
        return Ok(Verdict::Defines);
    }
    let (mut expander, mut printer) = (expand::Expander::default(), print::Printer::default());
    loop {
        let token = expander.next(state)?.token;
        if token.kind == Kind::End {
            // Windows は終わりを確かめるために、もう一度読む。
            state.next()?;
            return Ok(Verdict::Done(printer.finish(&state.pragmas)?));
        }
        printer.token(&state.sources, &mut state.pragmas, &token)?;
    }
}
