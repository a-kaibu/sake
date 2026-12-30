//! 状態を読むだけの IWICFormatConverter の方法。

use sake_image::Format;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::factory::components::Component;
use crate::format::format_of;
use crate::listed::Listed;
use crate::refusal::Refusal;
use crate::source::Objects;

#[cfg(test)]
mod tests;

/// CMYK の変換器を作ることを覚える所。
pub trait Inking {
    /// CMYK と他の形式の変換ができるかを尋ねられた。windowscodecs で初めてなら真。
    fn ink_asked(&mut self) -> bool;
}

/// [`can_convert`] の借りる状態。
pub struct State<'a, I> {
    /// WIC の物の表。
    pub objects: &'a Objects,
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// CMYK の変換器を作ることを覚える所。
    pub inking: I,
    /// GUID の部品。
    pub component: fn([u8; 16]) -> Component,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl<I: Inking> State<'_, I> {
    /// 番地の GUID の形式。登録されていて測っていない形式は `UnmeasuredFormat` で止まる。
    fn known_at(&mut self, addr: Va) -> Result<Option<Format>, Halt> {
        let guid = self.guest.read::<16>(addr)?;
        let known = format_of(guid);
        if known.is_none() && (self.component)(guid) == Component::Format {
            return Err(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into()));
        }
        Ok(known)
    }
}

/// IWICFormatConverter::CanConvert。
///
/// # 契約
/// - 拒む: WIC の物でない物は `NotWicObject` で止まる。形式を読めないか書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は、二つとも知っている形式なら 1、そうでなければ 0 を書いて S_OK (初期化の前でもよい)。部品の表か CMYK の変換器を初めて使えば最後のエラーは 0 @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wiccan::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::calls::tests::only_known_pairs_convert)
pub fn can_convert<I: Inking>(mut state: State<'_, I>, (this, from, to, out): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    if state.objects.kind_ref(this.0).is_none() {
        return Err(foreign());
    }
    if out.get() == 0 {
        return settled(Err(Stop::Refused(Refusal::InvalidArgument)));
    }
    let (from, to) = (state.known_at(from)?, state.known_at(to)?);
    let known = from.is_some() && to.is_some();
    let mut first = state.listed.reach(if known { Listed::Converters } else { Listed::Everything });
    if known && from != to && (from == Some(Format::Cmyk32) || to == Some(Format::Cmyk32)) {
        first |= state.inking.ink_asked();
    }
    state.guest.write(out, &u32::from(known).to_le_bytes())?;
    Ok(if first { Answer::fail(WinError::SUCCESS, 0) } else { Answer::new(0) })
}
