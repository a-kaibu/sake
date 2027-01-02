//! `DisplayConfigGetDeviceInfo`。

use sake_geom::Size;
use sake_core::end::Case;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{INVALID, TARGET, View, bytes, luid_words, signal};
use crate::cases::User32Case;
use crate::displaydevices::MONITOR_INTERFACE;

/// ERROR_GEN_FAILURE。
const FAILED: u32 = 31;
/// 要求の頭 (種類、大きさ、LUID、番号) の大きさ。
const HEADER: u32 = 20;
/// 出力の名前 (モニターの名)。
const MONITOR_NAME: &[u8] = b"HyperVMonitor";
/// アダプターの装置の口の名。
const ADAPTER_PATH: &[u8] = b"\\\\?\\VMBUS#{da0a7802-e377-4aac-8e77-0558eb1073f8}#{5620e0c7-8062-4dce-aeb7-520c7ef76171}#{5b45201d-f2f2-4f3b-85bb-30ff1f953599}";
/// 元の装置の名。
const SOURCE_NAME: &[u8] = crate::displaydevices::DEVICE;

/// 測った照会の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Info {
    SourceName,
    TargetName,
    PreferredMode,
    AdapterName,
    BaseType,
    AdvancedColor,
    SdrWhiteLevel,
}

/// 種類の番号の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Known(Info),
    /// 87 を返す。
    Invalid,
    Unmeasured,
}

/// 種類の番号 `kind` の意味。
///
/// # 契約
/// - 後: 測った番号は照会、32 より大きい番号は [`Kind::Invalid`]、他は [`Kind::Unmeasured`] @kani(user_display_config_kind)
const fn kind(kind: u32) -> Kind {
    match kind {
        1 => Kind::Known(Info::SourceName),
        2 => Kind::Known(Info::TargetName),
        3 => Kind::Known(Info::PreferredMode),
        4 => Kind::Known(Info::AdapterName),
        6 => Kind::Known(Info::BaseType),
        9 => Kind::Known(Info::AdvancedColor),
        11 => Kind::Known(Info::SdrWhiteLevel),
        33.. => Kind::Invalid,
        _ => Kind::Unmeasured,
    }
}

/// 照会 `info` の要求の大きさ。
const fn size(info: Info) -> u32 {
    match info {
        Info::SourceName => 84,
        Info::TargetName => 420,
        Info::PreferredMode => 80,
        Info::AdapterName => 276,
        Info::BaseType | Info::SdrWhiteLevel => 24,
        Info::AdvancedColor => 32,
    }
}

/// 要求の頭。
#[derive(Clone, Copy)]
struct Header {
    luid: [u32; 2],
    id: u32,
}

/// 頭の相手が、照会の答えられるものか。答えないときの戻り値。
///
/// # 契約
/// - 拒む: 測っていない番号と LUID の組は `Unsupported`
/// - 後: 元の名は LUID と番号 0 が合わなければ 31、出力の名とアダプターの名は LUID が違えば 87。アダプターの名は番号を見ない
///   @test(a_stranger_is_refused_as_measured) @test(sake::guests dispcfg::the_default_host_matches_windows)
fn addressed(info: Info, header: Header) -> Result<Option<u32>, Halt> {
    let ours = header.luid == luid_words();
    let unmeasured = Halt::Refused(Case::from(User32Case::DisplayConfig));
    match info {
        Info::SourceName => Ok((!ours || header.id != 0).then_some(FAILED)),
        Info::AdapterName => Ok((!ours).then_some(INVALID)),
        Info::TargetName if !ours => Ok(Some(INVALID)),
        Info::TargetName | Info::PreferredMode | Info::BaseType | Info::AdvancedColor | Info::SdrWhiteLevel => {
            if ours && header.id == TARGET { Ok(None) } else { Err(unmeasured) }
        }
    }
}

/// UTF-16 の文字の入れ物: `text` と終わりの 0 を置き、`units` 文字まで 0 で埋める。
fn wide(text: &[u8], units: usize) -> Vec<u8> {
    let mut out: Vec<u8> = text.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect();
    out.resize(units.saturating_mul(2), 0);
    out
}

/// `DisplayConfigGetDeviceInfo`。
///
/// # Errors
///
/// 読み書きできなければ access violation。測っていない照会の種類・相手は扱わない。
///
/// # 契約
/// - 後: NULL は 31。知らない種類か大きさの違う要求は 87。他は照会ごとの欄を書いて 0
///   @test(a_stranger_is_refused_as_measured) @test(sake::guests dispcfg::the_default_host_matches_windows)
pub fn display_config_get_device_info(mut view: View<'_>, (packet,): (Va,)) -> Result<Answer, Halt> {
    if packet.get() == 0 {
        return Ok(Answer::new(FAILED));
    }
    let [number, length, low, high, id] = view.guest.words::<5>(packet)?;
    let info = match kind(number) {
        Kind::Known(info) => info,
        Kind::Invalid => return Ok(Answer::new(INVALID)),
        Kind::Unmeasured => return Err(Halt::Refused(Case::from(User32Case::DisplayConfig))),
    };
    if length != size(info) {
        return Ok(Answer::new(INVALID));
    }
    if let Some(refusal) = addressed(info, Header { luid: [low, high], id })? {
        return Ok(Answer::new(refusal));
    }
    let body = packet.wrapping_add(HEADER);
    let image = match info {
        Info::SourceName => wide(SOURCE_NAME, 32),
        Info::TargetName => {
            let mut out = bytes(&[5, u32::MAX, 0x062E_6836, 0]);
            out.extend(wide(MONITOR_NAME, 64));
            out.extend(wide(MONITOR_INTERFACE, 128));
            out
        }
        Info::PreferredMode => {
            let Size { width, height } = view.home;
            let mut words = vec![width, height, 0];
            words.extend(signal(view.home));
            bytes(&words)
        }
        Info::AdapterName => wide(ADAPTER_PATH, ADAPTER_PATH.len().saturating_add(1)),
        Info::BaseType => bytes(&[u32::MAX]),
        Info::AdvancedColor => {
            let [flags] = view.guest.words::<1>(body)?;
            bytes(&[flags & !0xF, 0, 8])
        }
        Info::SdrWhiteLevel => bytes(&[1000]),
    };
    view.guest.write(Va::new(body.get()), &image)?;
    Ok(Answer::new(0))
}

/// [`kind`] の性質。
#[cfg(kani)]
pub(super) fn kind_is_total(number: u32) {
    let found = kind(number);
    assert_eq!(found == Kind::Invalid, number > 32);
    if let Kind::Known(info) = found {
        assert!(size(info) >= HEADER);
    }
}
