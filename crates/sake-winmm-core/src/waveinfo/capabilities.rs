//! waveOut の装置の能力を書く。

use sake_winapi::args::DataLength;
use sake_winapi::encoding::Encoding;
use sake_winapi::portable::SizeT;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{MMSYSERR_BADDEVICEID, MMSYSERR_INVALPARAM, MMSYSERR_NOERROR, Opening, WaveInfoCase, Waving};
use crate::wave::open::Route;

/// WAVEOUTCAPSA と WAVEOUTCAPSW の大きさ。
pub(super) const ANSI_LEN: u32 = 52;
pub(super) const WIDE_LEN: u32 = 84;
/// szPname の文字の数。
const PNAME_LEN: usize = 32;
/// WAVEOUTCAPSW の dwSupport の位置。
const WIDE_SUPPORT_AT: u32 = 80;
/// dwFormats と、wChannels (2) と wReserved1 (0) の語と、dwSupport。装置も WAVE_MAPPER も同じ。
const FORMATS: u32 = 0x000F_FFFF;
const CHANNELS: u32 = 2;
const SUPPORT: u32 = 0x0000_002E;

/// 音を出す先の説明のうち、先ごとに違う欄。
struct Caps {
    /// wMid と wPid。
    ids: u32,
    /// vDriverVersion。
    version: u32,
    /// szPname。
    pname: &'static str,
}

/// 先の説明。
///
/// # 契約
/// - 後: Windows の仮想の装置か Microsoft Sound Mapper の説明 @test(sake::guests waveinfo::the_default_host_matches_windows)
const fn caps_of(route: Route) -> Caps {
    match route {
        Route::Device => Caps { ids: 0x0064_0001, version: 0x0A00, pname: "Speakers (Scream (WDM))" },
        Route::Mapper => Caps { ids: 0x0002_0001, version: 0x0500, pname: "Microsoft Sound Mapper" },
    }
}

/// 能力の構造体の初めの部分: wMid と wPid、vDriverVersion、後ろを 0 で埋めた 32 文字の szPname。
///
/// # 契約
/// - 後: A 版は 40 バイト、W 版は 72 バイト @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
pub(crate) fn head(ids: u32, version: u32, pname: &str, chars: Encoding) -> Vec<u8> {
    let mut out: Vec<u8> = [ids, version].iter().flat_map(|word| word.to_le_bytes()).collect();
    let units = pname.encode_utf16().chain(std::iter::repeat(0)).take(PNAME_LEN);
    out.extend(units.map(u16::to_le_bytes).flat_map(|[low, high]| match chars {
        Encoding::Ansi => vec![low],
        Encoding::Wide => vec![low, high],
    }));
    out
}

impl Caps {
    /// WAVEOUTCAPSA か WAVEOUTCAPSW のバイト。
    ///
    /// # 契約
    /// - 後: wMid・wPid・vDriverVersion、後ろを 0 で埋めた 32 文字の szPname、dwFormats・wChannels・wReserved1 (0)・dwSupport @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
    fn bytes(&self, chars: Encoding) -> Vec<u8> {
        let mut out = head(self.ids, self.version, self.pname, chars);
        out.extend([FORMATS, CHANNELS, SUPPORT].iter().flat_map(|word| word.to_le_bytes()));
        out
    }
}

/// 説明を求める大きさと入れ物の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wish {
    /// 大きさ 0 で、何もせずに成功する。
    Nothing,
    /// 入れ物が NULL。
    NoRoom,
    /// 説明の初めのこの大きさを写す。
    Copy(u32),
    /// WAVEOUTCAPSW より小さく、写さずに MMSYSERR_INVALPARAM。
    Short,
    /// 構造体より大きい。
    Long,
}

impl Wish {
    /// 大きさ `size` と入れ物 `caps` の扱い。
    ///
    /// # 契約
    /// - 後: 大きさ 0、NULL の順に調べ、A 版は構造体の大きさまでをそのまま写し、W 版は構造体の大きさだけを写す @kani(wave_caps_sizes)
    pub(super) const fn of(chars: Encoding, size: u32, caps: u32) -> Wish {
        if size == 0 {
            return Wish::Nothing;
        }
        if caps == 0 {
            return Wish::NoRoom;
        }
        match chars {
            Encoding::Ansi if size <= ANSI_LEN => Wish::Copy(size),
            Encoding::Wide if size < WIDE_LEN => Wish::Short,
            Encoding::Wide if size == WIDE_LEN => Wish::Copy(size),
            Encoding::Ansi | Encoding::Wide => Wish::Long,
        }
    }
}

/// 写さない WAVEOUTCAPSW の dwSupport の位置に、仮想の装置の旗を足す。
///
/// # 契約
/// - 拒む: 読み書きできない位置
/// - 後: 元の語と旗の和を書く @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
fn flag_support(guest: &mut Guest<'_>, caps: Va) -> Result<(), Halt> {
    let refused = || Halt::Refused(WaveInfoCase::UnwritableWaveCaps.into());
    let at = Va::new(caps.get().checked_add(WIDE_SUPPORT_AT).ok_or_else(refused)?);
    let modified = guest.modify(at, |support| support | SUPPORT).map(drop);
    refuse_fault(modified, WaveInfoCase::UnwritableWaveCaps)
}

/// 説明の関数の処理。
///
/// # 契約
/// - 拒む: 構造体より大きい大きさ (Windows は後ろにも何かを書く) と、書けない入れ物
/// - 後: 大きさ 0 は MMSYSERR_NOERROR、NULL は MMSYSERR_INVALPARAM (どちらも最後のエラーを変えない)。無い装置は MMSYSERR_BADDEVICEID で、W 版だけが最後のエラーを 0 にする。他は説明を写して MMSYSERR_NOERROR、W 版の小さい大きさは仮想の装置の dwSupport の位置に旗を足すだけで MMSYSERR_INVALPARAM。どちらも最後のエラーは、開いている装置があれば ERROR_SXS_KEY_NOT_FOUND、無ければ 0 @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
fn dev_caps<W: Opening>(mut view: Waving<'_, W>, chars: Encoding, (device, caps, size): (SizeT, Va, DataLength)) -> Result<Answer, Halt> {
    let wish = Wish::of(chars, size.0, caps.get());
    match wish {
        Wish::Nothing => return Ok(Answer::new(MMSYSERR_NOERROR)),
        Wish::NoRoom => return Ok(Answer::new(MMSYSERR_INVALPARAM)),
        Wish::Copy(_) | Wish::Short | Wish::Long => {}
    }
    // uDeviceID は UINT_PTR で、32 ビットに収まらない番号はどの装置でもない。
    let named = match u32::try_from(device.0) {
        Ok(number) => view.named(number),
        Err(core::num::TryFromIntError { .. }) => None,
    };
    let Some(named) = named else {
        return Ok(match chars {
            Encoding::Ansi => Answer::new(MMSYSERR_BADDEVICEID),
            Encoding::Wide => Answer::fail(WinError::SUCCESS, MMSYSERR_BADDEVICEID),
        });
    };
    let error = if view.any_open() { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS };
    let answer = match wish {
        Wish::Copy(keep) => {
            let bytes: Vec<u8> = caps_of(named.route()).bytes(chars).into_iter().zip(0..keep).map(|(byte, _)| byte).collect();
            refuse_fault(view.guest.write(caps, &bytes), WaveInfoCase::UnwritableWaveCaps)?;
            MMSYSERR_NOERROR
        }
        Wish::Short => {
            if named.route() != Route::Mapper {
                flag_support(&mut view.guest, caps)?;
            }
            MMSYSERR_INVALPARAM
        }
        Wish::Nothing | Wish::NoRoom | Wish::Long => return Err(Halt::Refused(WaveInfoCase::LongWaveCaps.into())),
    };
    Ok(Answer::fail(error, answer))
}

/// waveOutGetDevCapsA。
///
/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSA @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 測っていない大きさと書けない入れ物は拒む。
pub fn wave_out_get_dev_caps_a<W: Opening>(view: Waving<'_, W>, args: (SizeT, Va, DataLength)) -> Result<Answer, Halt> {
    dev_caps(view, Encoding::Ansi, args)
}

/// waveOutGetDevCapsW。
///
/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSW @test(prop_caps_are_copied_to_the_asked_size) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 測っていない大きさと書けない入れ物は拒む。
pub fn wave_out_get_dev_caps_w<W: Opening>(view: Waving<'_, W>, args: (SizeT, Va, DataLength)) -> Result<Answer, Halt> {
    dev_caps(view, Encoding::Wide, args)
}
