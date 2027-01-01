//! MCI の文字列の命令の答えを、呼び出し元の入れ物へ書く。
//!
//! 規則は Windows 実機 (guest/mciwave.golden・mcistring.golden)。

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_num::host_len;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::Halt;
use sake_winfiles::path::encode_units;

use crate::code::Code;
use crate::layout::WideBuffer;
use crate::mci::MciCase;
use crate::unit::Unit;
use crate::wave::status::{STATUS_FORMAT, STATUS_MEDIA, STATUS_MODE, STATUS_READY, mode_name};

#[cfg(test)]
mod tests;

/// 数を答えるのに要る入れ物の文字数。符号つきの 32 ビットの十進の文字と終わりの 0 が収まる大きさ。
const NUMBER_ROOM: u32 = 12;

/// 文字列の命令の答え。入れ物に収まらないときの決まりが、種類ごとに違う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// 数。
    Number(u32),
    /// winmm の持つ語 (状態、真偽、時の単位、装置の種類)。
    Word(&'static str),
    /// info の、装置の名前。
    Product,
    /// info の、ファイルの完全な名前。
    File(String),
}

impl Said {
    /// 答えの文の全て。数は十進の文字、他はそのままの文。
    fn text(&self) -> String {
        match self {
            Said::Number(value) => value.to_string(),
            Said::Word(word) => (*word).to_owned(),
            Said::Product => "Sound".to_owned(),
            Said::File(full) => full.clone(),
        }
    }

    /// info の答えか。
    const fn informs(&self) -> bool {
        match self {
            Said::Product | Said::File(_) => true,
            Said::Number(_) | Said::Word(_) => false,
        }
    }
}

/// 真偽の答えの文字。
///
/// # 契約
/// - 後: 0 なら false、他は true @test(prop_status_words)
#[must_use]
pub const fn truth(value: u32) -> &'static str {
    if value == 0 { "false" } else { "true" }
}

/// status の項目と値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// 項目の番号。
    pub item: u32,
    /// 項目の値。
    pub value: u32,
}

/// status の項目と値の答え。`unit` は装置の時の単位。
///
/// # 契約
/// - 後: 状態と時の単位は名前、用意と媒体の有無は真偽、他は数 @test(prop_status_words) @test(sake::guests mciwave::the_default_host_matches_windows)
#[must_use]
pub const fn status_answer(unit: Option<Unit>, Reading { item, value }: Reading) -> Said {
    match (item, unit) {
        (STATUS_MODE, _) => Said::Word(mode_name(value)),
        (STATUS_FORMAT, Some(unit)) => Said::Word(unit.name()),
        (STATUS_MEDIA | STATUS_READY, _) => Said::Word(truth(value)),
        _ => Said::Number(value),
    }
}

/// 呼び出し元の答えの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// 文字の形。
    pub chars: Encoding,
    /// 入れ物の番地 (NULL は無い)。
    pub at: Va,
    /// 入れ物の文字数。
    pub size: u32,
}

/// 扱わない訳。
fn refused(case: MciCase) -> Halt {
    Halt::Refused(case.into())
}

impl Buffer {
    /// `text` の、終わりの 0 を除く長さ。
    fn length(self, text: &str, code_page: CodePage) -> Result<usize, Halt> {
        match self.chars {
            Encoding::Ansi => Ok(encoded(text, code_page)?.len()),
            Encoding::Wide => Ok(text.encode_utf16().count()),
        }
    }

    /// `text` と終わりの 0 を、NULL でなく、A 版で大きさ 0 でもない入れ物へ書く。
    fn put(self, guest: &mut Guest<'_>, code_page: CodePage, text: &str) -> Result<(), Halt> {
        if self.at.get() == 0 || self.chars == Encoding::Ansi && self.size == 0 {
            return Ok(());
        }
        let bytes = match self.chars {
            Encoding::Ansi => {
                let mut bytes = encoded(text, code_page)?;
                bytes.push(0);
                bytes
            }
            Encoding::Wide => text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(),
        };
        write(guest, self.at, &bytes)
    }

    /// 入れ物を空の文字列にする。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物
    /// - 後: NULL でなければ (W 版は大きさ 0 でも、A 版は大きさ 0 なら触れない)、初めの文字が 0 @test(prop_a_cleared_buffer_is_empty) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 書けない入れ物。
    pub fn clear(self, guest: &mut Guest<'_>, code_page: CodePage) -> Result<(), Halt> {
        self.put(guest, code_page, "")
    }

    /// `said` を入れ物へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物、コードページに無い文字、一文字が一つの単位でない文を縮めること
    /// - 後: 大きさ 0 なら [`Buffer::clear`] をして、info は MCIERR_PARAM_OVERFLOW、他は 0。NULL には書かず 0。数は 12 文字に満たない入れ物なら空にして MCIERR_PARAM_OVERFLOW。他は終わりの 0 と合わせて収まるだけ書き、ファイルの名前が縮んだときだけ MCIERR_PARAM_OVERFLOW。W 版の info は入れ物の終わりの文字も 0 @test(prop_answers_fit_the_buffer) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 書けない入れ物か、扱わない文字。
    pub fn answer(self, guest: &mut Guest<'_>, code_page: CodePage, said: &Said) -> Result<Result<(), Code>, Halt> {
        let Some(last) = self.size.checked_sub(1) else {
            self.clear(guest, code_page)?;
            return Ok(if said.informs() { Err(Code::AnswerOverflow) } else { Ok(()) });
        };
        if self.at.get() == 0 {
            return Ok(Ok(()));
        }
        if matches!(said, Said::Number(_)) && self.size < NUMBER_ROOM {
            self.clear(guest, code_page)?;
            return Ok(Err(Code::AnswerOverflow));
        }
        let text = said.text();
        let room = host_len(last);
        let cut = self.length(&text, code_page)? > room;
        let kept = if !cut {
            text.as_str()
        } else if text.is_ascii() {
            text.get(..room).ok_or(refused(MciCase::UnmeasuredAnsiName))?
        } else {
            return Err(refused(MciCase::UnmeasuredAnsiName));
        };
        self.put(guest, code_page, kept)?;
        if said.informs() && self.chars == Encoding::Wide {
            write(guest, Va::new(WideBuffer { at: self.at.get(), last }.last_at()), &[0, 0])?;
        }
        Ok(if cut && matches!(said, Said::File(_)) { Err(Code::AnswerOverflow) } else { Ok(()) })
    }
}

/// `text` の既定の ANSI のコードページのバイト。
fn encoded(text: &str, code_page: CodePage) -> Result<Vec<u8>, Halt> {
    let units: Vec<u16> = text.encode_utf16().collect();
    encode_units(&units, code_page).map_err(|_| refused(MciCase::UnmeasuredAnsiName))
}

/// 入れ物の番地へ書く。
fn write(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_| refused(MciCase::UnwritableAnswerBuffer))
}
