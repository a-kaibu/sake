//! CPU の並び (`GetLogicalProcessorInformation`・`GetLogicalProcessorInformationEx`)。項目の中身は [`crate::processor`]。
//!
//! Windows 実機で測った断り方 (guest/machinfo.golden・guest/lpix.golden):
//! - 入れ物が足りなければ要る大きさを書き、ERROR_INSUFFICIENT_BUFFER で FALSE。
//! - 成功は最後のエラーを変えない。大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。
//! - `Ex` は知らない種類を ERROR_GEN_FAILURE (64 ビットは大きさに 0 を書く)、足りる大きさで書けない入れ物を渡すと ERROR_NOACCESS にする。

use sake_winapi::args::Number;
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{OrFault, Va};
use sake_winapi::portable::ProcessorInfoAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::Processors;
use crate::memory::regions::At as Offset;
use crate::processor::legacy::{self, BYTES};
use crate::processor::{Query, Width, answer, asked};

/// ERROR_GEN_FAILURE
const GEN_FAILURE: WinError = WinError::code::<31>();

/// `GetLogicalProcessorInformation(入れ物, 大きさ)`。
///
/// # Errors
///
/// 大きさの欄を読めないか、書けなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。要る大きさを `*length` に書き、入れ物が足りなければ何も書かずに ERROR_INSUFFICIENT_BUFFER で FALSE、足りれば表を書いて TRUE (最後のエラーは変えない) @test(the_list_is_written_only_when_it_fits) @test(sake::guests machinfo::the_default_host_matches_windows)
pub fn get_logical_processor_information(mut state: Processors<'_>, (buffer, length): (Va, Va)) -> Result<Answer, Halt> {
    if length.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let given = u32::from_le_bytes(state.guest.read(length)?);
    if given >= BYTES {
        state.guest.write(buffer, &legacy::table())?;
    }
    state.guest.write(length, &BYTES.to_le_bytes())?;
    Ok(if given < BYTES { Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE) } else { Answer::new(TRUE) })
}

/// `GetLogicalProcessorInformationEx(種類, 入れ物, 大きさ)`。
///
/// # Errors
///
/// 大きさの欄を読み書きできなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER、知らない種類は ERROR_GEN_FAILURE (64 ビットは大きさに
///   0 を書く)、足りる大きさで書けない入れ物は ERROR_NOACCESS。他は項目を書き、要る大きさを返す。足りなければ
///   ERROR_INSUFFICIENT_BUFFER で FALSE @test(the_list_is_written_only_when_it_fits) @test(sake::guests lpix::the_default_host_matches_windows)
pub fn get_logical_processor_information_ex(mut state: Processors<'_>, (relationship, buffer, length): (Number, ProcessorInfoAt, Va)) -> Result<Answer, Halt> {
    let buffer = buffer.at();
    if length.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let Some(asked) = asked(relationship.0) else {
        // 64 ビットは大きさに 0 を書き、32 ビットはそのままにする。
        if state.word == Word::Wide {
            state.guest.write(length, &0_u32.to_le_bytes())?;
        }
        return Ok(Answer::fail(GEN_FAILURE, FALSE));
    };
    let capacity = u32::from_le_bytes(state.guest.read(length)?);
    let width = match state.word {
        Word::Narrow => Width::Four,
        Word::Wide => Width::Eight,
    };
    let answer = answer(Query { asked, width, capacity });
    if answer.fits
        && let Err(fault) = state.guest.writable(buffer, sake_num::host_len(answer.need)).or_fault()?
    {
        return Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE));
    }
    for (at, bytes) in &answer.writes {
        state.guest.write(Va::new(Offset { base: buffer.get(), offset: *at }.address()), bytes)?;
    }
    state.guest.write(length, &answer.need.to_le_bytes())?;
    Ok(if answer.fits { Answer::new(TRUE) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE) })
}
