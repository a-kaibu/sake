//! 機械の名前 (kernel32 の `GetComputerNameA`・`GetComputerNameW`・`GetComputerNameExW`)。
//!
//! sake の機械の名前はいつも同じ [`NAME`]。Windows 実機 (guest/wideenv.golden の computer.*) で測った規則: 大きさは文字の数で
//! 渡し、終わりの 0 も収まれば書いて、0 を含まない長さを大きさの所へ書く。最後のエラーは成功でも ERROR_ENVVAR_NOT_FOUND に
//! なる。足りなければ入れ物には書かず、0 を含めた要る大きさを
//! 書いて FALSE と ERROR_BUFFER_OVERFLOW。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::word::{FALSE, TRUE};

/// sake の機械の名前。
pub const NAME: [u8; 4] = *b"SAKE";
/// 名前の長さ (0 を含まない)。
const NAME_LEN: u32 = 4;
const _: () = assert!(NAME.len() == 4, "NAME_LEN は名前の長さ");

/// 大きさ `size` 文字の入れ物に名前と終わりの 0 が収まるかと、大きさの所へ書く値。
///
/// # 契約
/// - 後: 名前の長さより大きければ (収まる, 名前の長さ)、他は (収まらない, 0 を含めた長さ) @kani(computer_name_answer) @test(sake::guests wideenv::the_default_host_matches_windows)
const fn fitting(size: u32) -> (bool, u32) {
    if size > NAME_LEN { (true, NAME_LEN) } else { (false, NAME_LEN.saturating_add(1)) }
}

/// 終わりの 0 を含む、UTF-16 の名前のバイト。
fn wide_name() -> Vec<u8> {
    NAME.into_iter().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes()).collect()
}

/// 機械の名前 `text` (終わりの 0 を含むバイト) を `buffer` へ書く。
///
/// 収まれば名前と 0 を書いて長さを `size` へ書き、TRUE と ERROR_ENVVAR_NOT_FOUND。収まらなければ要る大きさを `size` へ書いて FALSE と ERROR_BUFFER_OVERFLOW。
fn computer_name(mut guest: Guest<'_>, (buffer, size): (Va, Va), text: &[u8]) -> Result<Answer, Halt> {
    let [given] = guest.words::<1>(size)?;
    let (fits, told) = fitting(given);
    if fits {
        guest.write(buffer, text)?;
    }
    guest.write(size, &told.to_le_bytes())?;
    Ok(if fits { Answer::fail(WinError::ENVVAR_NOT_FOUND, TRUE) } else { Answer::fail(WinError::BUFFER_OVERFLOW, FALSE) })
}

/// `GetComputerNameA(入れ物, 大きさ)`。
///
/// # 契約
/// - 後: ANSI のバイトで答える @test(any_size_gets_the_name_or_the_needed_size) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// # Errors
/// 大きさを読めないか、書けなければ例外。
pub fn get_computer_name_a(guest: Guest<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    let text: Vec<u8> = NAME.into_iter().chain([0]).collect();
    computer_name(guest, args, &text)
}

/// `GetComputerNameW(入れ物, 大きさ)`。
///
/// # 契約
/// - 後: UTF-16 のバイトで答える @test(any_size_gets_the_name_or_the_needed_size) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// # Errors
/// [`get_computer_name_a`] と同じ。
pub fn get_computer_name_w(guest: Guest<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    computer_name(guest, args, &wide_name())
}

/// ホストの名前を尋ねる COMPUTER_NAME_FORMAT (NetBIOS・DNS のホスト名と、それぞれの Physical)。ドメインを含む形は測っていない。
const HOST_FORMATS: [u32; 4] = [0, 1, PHYSICAL, 5];
/// ComputerNamePhysicalNetBIOS。これより前の形は、クラスタの仮の名前も答える形。
const PHYSICAL: u32 = 4;

/// ドメインを持たない機械で、名前が空になる形 (DnsDomain と PhysicalDnsDomain)。
const DOMAIN_FORMATS: [u32; 2] = [2, 6];
/// COMPUTER_NAME_FORMAT の数。
const FORMATS: u32 = 8;

/// 拡張の形の答え。`name` は終わりの 0 を含まない長さ、`text` は 0 を含むバイト。
///
/// 収まれば書いて長さを `size` へ書き TRUE (Physical でない形は、GetComputerNameW と同じに成功でも最後のエラーを置く)。
/// 収まらないか入れ物が NULL なら、0 を含めた大きさを書いて FALSE と ERROR_MORE_DATA (guest/computernameex.golden)。
fn extended(mut guest: Guest<'_>, (format, buffer, size): (Number, Va, Va), (name, text): (u32, &[u8])) -> Result<Answer, Halt> {
    let [given] = guest.words::<1>(size)?;
    let fits = buffer.get() != 0 && given > name;
    if fits {
        guest.write(buffer, text)?;
    }
    guest.write(size, &if fits { name } else { name.saturating_add(1) }.to_le_bytes())?;
    Ok(if !fits {
        Answer::fail(WinError::MORE_DATA, FALSE)
    } else if format.0 < PHYSICAL {
        Answer::fail(WinError::ENVVAR_NOT_FOUND, TRUE)
    } else {
        Answer::new(TRUE)
    })
}

/// `GetComputerNameExA(形, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 大きさを読めないか、書けなければ例外
/// - 後: 形が 8 以上は FALSE と ERROR_INVALID_PARAMETER。ドメインの形は空の名前、他は名前を返す。収まれば名前と 0 を書いて長さを `size` へ書き TRUE (Physical でない形は最後のエラーを ERROR_ENVVAR_NOT_FOUND にする)。収まらないか NULL なら 0 を含めた大きさを書いて FALSE と ERROR_MORE_DATA @test(the_extended_forms_answer_by_format) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_computer_name_ex_a(guest: Guest<'_>, args: (Number, Va, Va)) -> Result<Answer, Halt> {
    let format = args.0.0;
    if format >= FORMATS {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if DOMAIN_FORMATS.contains(&format) {
        return extended(guest, args, (0, &[0]));
    }
    extended(guest, args, (NAME_LEN, &NAME.into_iter().chain([0]).collect::<Vec<u8>>()))
}

/// `GetComputerNameExW`。`GetComputerNameW` と違い、足りなければ ERROR_MORE_DATA。
///
/// # 契約
/// - 拒む: ホストの名前でない形は扱わない。大きさを読めないか、書けなければ例外
/// - 後: 名前と 0 が収まれば書いて長さを `size` へ書き TRUE (Physical でない形は最後のエラーを ERROR_ENVVAR_NOT_FOUND にする)。収まらないか入れ物が NULL なら、0 を含めた大きさを `size` へ書いて FALSE と ERROR_MORE_DATA @test(any_size_gets_the_name_or_the_needed_size) @test(sake::guests computernameex::the_default_host_matches_windows) @test(sake::guests x64computernameex::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない形、読み書きできない番地。
pub fn get_computer_name_ex_w(guest: Guest<'_>, args: (Number, Va, Va)) -> Result<Answer, Halt> {
    if !HOST_FORMATS.contains(&args.0.0) {
        return Err(Halt::Refused(Kernel32Case::ComputerNameFormat.into()));
    }
    extended(guest, args, (NAME_LEN, &wide_name()))
}
