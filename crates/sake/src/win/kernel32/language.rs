//! 言語の名前 (kernel32 と version の `VerLanguageNameA`・`W`)。
//!
//! 画面の言語は既定の ANSI コードページの地域の言語で、名前の表と書き方は [`sake_kernel32_core::language`]。

use sake_kernel32_core::codepage::Encoded;
use sake_kernel32_core::codepage::western;
use sake_kernel32_core::language::{english, japanese, narrow, wide};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::Number;
use crate::win::ctx::{Ctx, SetsLastError};
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cases::Kernel32Case;
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932;

/// kernel32 の言語の名前の関数。
pub static APIS: [Api; 2] = [api!(Kernel32, "VerLanguageNameA", name_a), api!(Kernel32, "VerLanguageNameW", name_w)];

/// `VerLanguageName(言語 ID, 受け取り先, 大きさ)` の引数。
pub type Arguments = (Number, Va, Number);

/// 呼んだ形 (A か W) と API の名前。
#[derive(Clone, Copy, Debug)]
pub enum Form {
    /// ANSI コードページのバイト。
    Ansi(&'static str),
    /// UTF-16。
    Wide(&'static str),
}

/// # 契約
/// - 拒む: 日本語の画面で名前を測っていない言語 ID は `Unsupported`
/// - 後: 言語 ID の下の 16 ビットの名前を大きさに収まるだけ書き、書いた長さを返す。最後のエラーは、プロセスで初めての呼び出しだけ 0 にし
///   (guest/verlangids.golden の first・guest/verlangfirst.golden)、他は変えない。受け取り先に書けなければ
///   access violation @test(sake::guests verlangids::the_default_host_matches_windows) @test(sake::guests verlang::the_default_host_matches_windows) @test(sake::guests verlangfirst::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
/// - 変える: ctx
pub fn language_name<L: SetsLastError>(ctx: &mut Ctx<'_, '_, L>, form: Form, (id, out, size): Arguments) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let [low, high, _, _] = id.0.to_le_bytes();
    let id = u16::from_le_bytes([low, high]);
    let (Form::Ansi(api) | Form::Wide(api)) = form;
    let name = match code_page {
        CodePage::Western => english(id),
        CodePage::Japanese => japanese(id).ok_or_else(|| unsupported(api, Kernel32Case::UnmeasuredLanguageName))?,
    };
    let units: Vec<u16> = name.encode_utf16().collect();
    if !ctx.core().language_names_loaded {
        ctx.parts().1.language_names_loaded = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let filled = match form {
        Form::Wide(_) => wide(&units, size.0),
        Form::Ansi(_) => {
            let chars: Vec<Encoded> = units
                .iter()
                .map(|&unit| match code_page {
                    CodePage::Western => western::encode(unit, true),
                    CodePage::Japanese => cp932::encode(unit, false),
                })
                .collect();
            narrow(&chars, size.0)
        }
    };
    let Some(filled) = filled else { return Ok(Reply::Return(0)) };
    if let Err(reply) = ctx.write_or_raise(out, &filled.bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(filled.count))
}

fn name_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: Arguments) -> Result<Reply, End> {
    language_name(ctx, Form::Ansi("VerLanguageNameA"), args)
}

fn name_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: Arguments) -> Result<Reply, End> {
    language_name(ctx, Form::Wide("VerLanguageNameW"), args)
}
