//! OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA、CharLowerA・W・BuffA・BuffW と CharUpperA・W・BuffA・BuffW。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_num::Clamped as _;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Letter, Mapping, japanese_letters, letter_byte, map};
use crate::cases::User32Case;

/// バイトの写しの関数の借りる状態。
pub struct Copying<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// ANSI コードページ。
    pub pages: CodePage,
}

/// どこまで写すか。
#[derive(Clone, Copy)]
enum Span {
    /// 終わりの 0 まで (0 も写す)。
    Terminated,
    /// この数だけ。
    Counted(u32),
}

/// 一度に読む最も多いバイトの数 (長さの全てを先に割り当てない)。
const PIECE: usize = 4096;

/// 扱わない使い方の止まり方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `at` の `span` のバイト。読めなければ扱わない。
fn source(guest: &mut Guest<'_>, at: Va, span: Span) -> Result<Vec<u8>, Halt> {
    let unreadable = || refused(User32Case::UnreadableWritableMemory);
    match span {
        Span::Terminated => {
            let Ok(text) = guest.c_string(at, usize::MAX).or_fault()? else { return Err(unreadable()) };
            let mut bytes = text.ok_or_else(unreadable)?;
            bytes.push(0);
            Ok(bytes)
        }
        Span::Counted(count) => {
            let count = usize::clamped(count);
            let mut bytes = Vec::new();
            let mut next = at;
            while bytes.len() < count {
                let mut piece = vec![0; count.saturating_sub(bytes.len()).min(PIECE)];
                let Ok(()) = guest.read_into(next, &mut piece).or_fault()? else { return Err(unreadable()) };
                next = Va::new(next.get().wrapping_add(u32::clamped(piece.len())));
                bytes.append(&mut piece);
            }
            Ok(bytes)
        }
    }
}

/// `at` へ書く。書けなければ扱わない。
fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    let Ok(()) = guest.write(at, bytes).or_fault()? else { return Err(refused(User32Case::UnreadableWritableMemory)) };
    Ok(())
}

/// 先が元の中 (元より後ろ) を指すか (Windows は 1 バイトずつ写すので、写した文字を元として読み直す)。
fn reads_back(from: u32, len: usize, to: u32) -> bool {
    let end = u64::from(from).saturating_add(u64::clamped(len));
    from < to && u64::from(to) < end
}

/// 元の `span` のバイトを写して先へ書く (NULL は呼ぶ側で調べてある)。
fn rewrite(state: &mut Copying<'_>, mapping: Mapping, span: Span, (from, to): (Va, Va)) -> Result<(), Halt> {
    let bytes = source(&mut state.guest, from, span)?;
    if reads_back(from.get(), bytes.len(), to.get()) {
        return Err(refused(User32Case::DestInsideSourceTail));
    }
    let mapped = if let (Mapping::Letter(letter), CodePage::Japanese) = (mapping, state.pages) {
        japanese_letters(&bytes, letter)
    } else {
        let mapped: Option<Vec<u8>> = bytes.iter().map(|&byte| map(state.pages, mapping, byte)).collect();
        mapped.ok_or_else(|| refused(User32Case::Cp932DoubleByteOrUnmapped))?
    };
    put(&mut state.guest, to, &mapped)
}

/// OemToCharA と CharToOemA の形。
fn convert(mut state: Copying<'_>, mapping: Mapping, (from, to): (Va, Va)) -> Result<Answer, Halt> {
    if from.get() == 0 || to.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    rewrite(&mut state, mapping, Span::Terminated, (from, to))?;
    Ok(Answer::new(TRUE))
}

/// Buff の形。
fn convert_buff(mut state: Copying<'_>, mapping: Mapping, (from, to, length): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if from.get() == 0 || to.get() == 0 {
        return Err(refused(User32Case::UnmeasuredNullSourceOrDest));
    }
    rewrite(&mut state, mapping, Span::Counted(length.0), (from, to))?;
    Ok(Answer::new(TRUE))
}

/// 上位の語が 0 の引数 (一つの文字) の、下位の語。
fn single(arg: u32) -> Option<u16> {
    u16::try_from(arg).ok()
}

/// CharLowerA と CharUpperA の形。
fn letters_a(mut state: Copying<'_>, letter: Letter, text: Va) -> Result<Answer, Halt> {
    if let Some(unit) = single(text.get()) {
        let Ok(byte) = u8::try_from(unit) else { return Err(refused(User32Case::UnmeasuredWideChar)) };
        let mapped = letter_byte(state.pages, letter, byte).ok_or_else(|| refused(User32Case::Cp932DoubleByteOrUnmapped))?;
        return Ok(Answer::new(u32::from(mapped)));
    }
    rewrite(&mut state, Mapping::Letter(letter), Span::Terminated, (text, text))?;
    Ok(Answer::new(text.get()))
}

/// CharLowerBuffA と CharUpperBuffA の形。
fn letters_buff_a(mut state: Copying<'_>, letter: Letter, (text, length): (Va, DataLength)) -> Result<Answer, Halt> {
    if length.0 == 0 {
        return Ok(Answer::new(0));
    }
    if text.get() == 0 {
        return Err(refused(User32Case::UnmeasuredNullNonzeroLength));
    }
    rewrite(&mut state, Mapping::Letter(letter), Span::Counted(length.0), (text, text))?;
    Ok(Answer::new(length.0))
}

/// 単位の列 `span` を同じ場所で写す。
fn rewrite_units(guest: &mut Guest<'_>, letter: Letter, span: Span, text: Va) -> Result<(), Halt> {
    let units = match span {
        Span::Terminated => {
            let unreadable = || refused(User32Case::UnreadableWritableMemory);
            let Ok(units) = guest.wide_string(text, usize::MAX).or_fault()? else { return Err(unreadable()) };
            let mut units = units.ok_or_else(unreadable)?;
            units.push(0);
            units
        }
        Span::Counted(count) => {
            let bytes = source(guest, text, Span::Counted(count.saturating_mul(2)))?;
            let (pairs, _) = bytes.as_chunks::<2>();
            pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
        }
    };
    let data: Vec<u8> = units.iter().flat_map(|&unit| letter.apply(unit).to_le_bytes()).collect();
    put(guest, text, &data)
}

/// CharLowerW と CharUpperW の形。
fn letters_w(mut state: Copying<'_>, letter: Letter, text: Va) -> Result<Answer, Halt> {
    if let Some(unit) = single(text.get()) {
        return Ok(Answer::new(u32::from(letter.apply(unit))));
    }
    rewrite_units(&mut state.guest, letter, Span::Terminated, text)?;
    Ok(Answer::new(text.get()))
}

/// CharLowerBuffW と CharUpperBuffW の形。
fn letters_buff_w(mut state: Copying<'_>, letter: Letter, (text, length): (Va, DataLength)) -> Result<Answer, Halt> {
    if length.0 == 0 {
        return Ok(Answer::new(0));
    }
    if text.get() == 0 {
        return Err(refused(User32Case::UnmeasuredNullNonzeroLength));
    }
    rewrite_units(&mut state.guest, letter, Span::Counted(length.0), text)?;
    Ok(Answer::new(length.0))
}

/// OemToCharA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests oemchar::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn oem_to_char_a(state: Copying<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    convert(state, Mapping::ToChar, args)
}

/// CharToOemA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests oemchar::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_to_oem_a(state: Copying<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    convert(state, Mapping::ToOem, args)
}

/// OemToCharBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests oemchar::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn oem_to_char_buff_a(state: Copying<'_>, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    convert_buff(state, Mapping::ToChar, args)
}

/// CharToOemBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests oemchar::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_to_oem_buff_a(state: Copying<'_>, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    convert_buff(state, Mapping::ToOem, args)
}

/// CharLowerA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charlower::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_lower_a(state: Copying<'_>, args: (Va,)) -> Result<Answer, Halt> {
    letters_a(state, Letter::Lower, args.0)
}

/// CharLowerBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charlower::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_lower_buff_a(state: Copying<'_>, args: (Va, DataLength)) -> Result<Answer, Halt> {
    letters_buff_a(state, Letter::Lower, args)
}

/// CharLowerW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charlower::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_lower_w(state: Copying<'_>, args: (Va,)) -> Result<Answer, Halt> {
    letters_w(state, Letter::Lower, args.0)
}

/// CharLowerBuffW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests chartype::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_lower_buff_w(state: Copying<'_>, args: (Va, DataLength)) -> Result<Answer, Halt> {
    letters_buff_w(state, Letter::Lower, args)
}

/// CharUpperA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charupper::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_upper_a(state: Copying<'_>, args: (Va,)) -> Result<Answer, Halt> {
    letters_a(state, Letter::Upper, args.0)
}

/// CharUpperBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charupper::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_upper_buff_a(state: Copying<'_>, args: (Va, DataLength)) -> Result<Answer, Halt> {
    letters_buff_a(state, Letter::Upper, args)
}

/// CharUpperW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests charupper::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_upper_w(state: Copying<'_>, args: (Va,)) -> Result<Answer, Halt> {
    letters_w(state, Letter::Upper, args.0)
}

/// CharUpperBuffW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: 実機と同じ答えと先の内容 @test(sake::guests chartype::the_default_host_matches_windows) @test(the_copies_keep_ascii_and_answer_their_shape)
pub fn char_upper_buff_w(state: Copying<'_>, args: (Va, DataLength)) -> Result<Answer, Halt> {
    letters_buff_w(state, Letter::Upper, args)
}
