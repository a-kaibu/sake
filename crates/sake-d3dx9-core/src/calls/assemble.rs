//! D3DXCreateBuffer と D3DXAssembleShader。文の組み立ては [`sake_shader::assemble`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use sake_save::Save;
use sake_shader::assemble::{Assembly, assemble};
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{Need, refused};
use crate::cases::D3dx9Case;

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// E_OUTOFMEMORY。
const OUT_OF_MEMORY: u32 = 0x8007_000E;
/// D3DXSHADER_SKIPVALIDATION。
const SKIP_VALIDATION: u32 = 2;

/// バッファの関数の借りる状態。
pub struct Buffers<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// D3DXAssembleShader を一度でも呼んだか。
    pub assembled: &'a mut bool,
}

/// D3DXCreateBuffer の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Buffering {
    out: Va,
}

/// D3DXCreateBuffer — `size` バイトの ID3DXBuffer を作る。
pub struct CreateBuffer;

impl Operation for CreateBuffer {
    type Args = (DataLength, Va);
    type State<'a> = Buffers<'a>;
    type Ask = Need;
    type Next = Buffering;

    /// # 契約
    /// - 後: NULL の出力先は D3DERR_INVALIDCALL。他はバッファを頼む @test(tests::a_buffer_is_written_out_unless_the_heap_is_full)
    fn start(_: Buffers<'_>, (size, out): (DataLength, Va)) -> Result<Step<Need, Buffering>, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        Ok(Step::Ask(Need::Blob(size.0), Buffering { out }))
    }

    /// # 契約
    /// - 拒む: 出力先に書けなければ access violation
    /// - 後: ヒープに入らない大きさは出力先を変えず E_OUTOFMEMORY で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。他は新しいバッファを書いて S_OK @test(tests::a_buffer_is_written_out_unless_the_heap_is_full)
    fn resume(mut state: Buffers<'_>, Buffering { out }: Buffering, reply: Returned) -> Result<Step<Need, Buffering>, Halt> {
        if reply.value == 0 {
            return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_MEMORY)));
        }
        state.guest.write(out, &reply.value.to_le_bytes())?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// D3DXAssembleShader の続き。
#[derive(Clone, Debug, Save)]
pub enum Assembling {
    /// 知らせの文の ID3DXBuffer を作る。
    Messages {
        /// 出力先。
        out: Va,
        /// 終わりの 0 を含む文。
        said: Vec<u8>,
        /// 答え。
        answer: Answer,
    },
    /// 答える。
    Done(Answer),
}

/// D3DXAssembleShader — シェーダーの文を語の列に組み立てる。
pub struct AssembleShader;

/// 知らせの文のバッファを頼む。
const fn say(out: Va, said: Vec<u8>, answer: Answer) -> Step<Need, Assembling> {
    Step::Ask(Need::Fill { out, bytes: said }, Assembling::Done(answer))
}

impl Operation for AssembleShader {
    type Args = (Va, DataLength, Va, Va, Flags, Va, Va);
    type State<'a> = Buffers<'a>;
    type Ask = Need;
    type Next = Assembling;

    /// # 契約
    /// - 拒む: 定義の列か取り込みの口、[`D3dx9Case::OtherFlags`] の旗、読めない文、測っていない文と誤り、検査を省く旗の付いた誤りのある文なら止まる。出力先に書けなければ access violation
    /// - 後: NULL の文は空の文と同じ。[`assemble`] の語の ID3DXBuffer と S_OK か、NULL と失敗の値。知らせの文は終わりの 0 まで含む ID3DXBuffer。NULL の出力先には書かない。最後のエラーはプロセスで初めての呼び出しだけが 0 にする @test(tests::the_first_assembly_clears_the_last_error)
    fn start(mut state: Buffers<'_>, (source, len, defines, include, flags, shader, messages): (Va, DataLength, Va, Va, Flags, Va, Va)) -> Result<Step<Need, Assembling>, Halt> {
        if defines.get() != 0 || include.get() != 0 {
            return Err(refused(D3dx9Case::DefinesOrInclude));
        }
        if flags.0 & !SKIP_VALIDATION != 0 {
            return Err(refused(D3dx9Case::OtherFlags));
        }
        let text = if source.get() == 0 {
            Vec::new()
        } else {
            refuse_fault(state.guest.read_vec(source, sake_num::host_len(len.0)), D3dx9Case::UnreadableSource)?
        };
        let Assembly { outcome, messages: said } = assemble(&text).map_err(|case| refused(case.into()))?;
        let (result, words) = match outcome {
            Ok(words) => (S_OK, Some(words)),
            Err(_) if flags.0 != 0 => return Err(refused(D3dx9Case::SkippedErrors)),
            Err(result) => (result, None),
        };
        let first = !core::mem::replace(state.assembled, true);
        let answer = if first { Answer::fail(WinError::SUCCESS, result) } else { Answer::new(result) };
        let mut said = said.into_bytes();
        said.push(0);
        if let Some(words) = words {
            let bytes = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            return Ok(Step::Ask(Need::Fill { out: shader, bytes }, Assembling::Messages { out: messages, said, answer }));
        }
        state.guest.write_optional_words(shader, &[0])?;
        Ok(say(messages, said, answer))
    }

    /// # 契約
    /// - 後: 語のバッファの次に知らせの文のバッファを頼み、済んだら答える @test(tests::the_first_assembly_clears_the_last_error)
    fn resume(_: Buffers<'_>, next: Assembling, _: Returned) -> Result<Step<Need, Assembling>, Halt> {
        Ok(match next {
            Assembling::Messages { out, said, answer } => say(out, said, answer),
            Assembling::Done(answer) => Step::Done(answer),
        })
    }
}
