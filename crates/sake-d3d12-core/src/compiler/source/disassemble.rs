//! D3DDisassemble: 引数を確かめ、入れ物を文 ([`sake_shader::disassemble`]) にして ID3DBlob に入れる。

use sake_shader::disassemble::{Look, Stop, text};
use sake_winapi::args::Flags;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::blob::NewBlob;
use super::super::cases::D3dcompilerCase;
use super::super::container::{E_FAIL, open};
use super::super::{INVALID_CALL, old_program};
use super::{E_INVALIDARG, S_OK, c_text};

/// D3DDisassemble — シェーダーの入れ物の本体を、読める文にする。
pub struct Disassemble;

/// `value` で答えて終わる。
const fn done(value: u32) -> Result<Step<NewBlob, WordOut>, Halt> {
    Ok(Step::Done(Answer::new(value)))
}

impl Operation for Disassemble {
    type Args = (Va, ByteSize, Flags, Va, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = WordOut;

    /// # 契約
    /// - 後: 出力先を NULL にしてから、知らない旗と NULL の入れ物は D3DERR_INVALIDCALL、0 の大きさは E_INVALIDARG、壊れた入れ物・検査和の違い・本体の無い入れ物・無い段の本体は E_FAIL。他は、NUL で終わる文の ID3DBlob と S_OK @test(sake::guests d3dasmargs::the_default_host_matches_windows) @test(sake::guests d3dasmflags::the_default_host_matches_windows) @test(sake::guests d3dasmhead::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (data, size, flags, comments, out): Self::Args) -> Result<Step<NewBlob, WordOut>, Halt> {
        guest.write(out.at(), &out.encoded(0))?;
        let Some(look) = Look::of(flags.0).filter(|_| data.get() != 0) else { return done(INVALID_CALL) };
        if size.0 == 0 {
            return done(E_INVALIDARG);
        }
        if size.0 > 4 && old_program(u32::from_le_bytes(guest.read(data)?)) {
            return Err(Halt::Refused(D3dcompilerCase::OldProgram.into()));
        }
        let Ok(container) = open(&mut guest, data, size.0)? else { return done(E_FAIL) };
        let comments = c_text(&mut guest, comments.get())?;
        match text(&container, look, &comments) {
            Ok(text) => Ok(Step::Ask(NewBlob(text), out)),
            Err(Stop::Fail) => done(E_FAIL),
            Err(Stop::Strange) => Err(Halt::Refused(D3dcompilerCase::StrangeProgram.into())),
        }
    }

    fn resume(mut guest: Guest<'_>, out: WordOut, blob: u32) -> Result<Step<NewBlob, WordOut>, Halt> {
        guest.write(out.at(), &out.encoded(blob))?;
        done(S_OK)
    }
}
