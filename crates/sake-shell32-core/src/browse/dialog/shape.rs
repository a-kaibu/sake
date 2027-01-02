//! 幅 (32 ビットか x64) で形の変わる構造体: BROWSEINFO、NMTREEVIEWA、TVINSERTSTRUCTA。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::{BrowseCase, refused, words};

/// BROWSEINFO の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Info {
    pub(super) owner: u32,
    pub(super) root: u32,
    pub(super) display: u32,
    pub(super) title: u32,
    pub(super) flags: u32,
    pub(super) callback: u32,
    /// LPARAM。呼び返しに番地の幅のまま渡す。
    pub(super) param: u64,
}

/// x64 の番地の欄の下の 32 ビット。sake のプロセスの番地は 4 GiB より下。
fn low(pair: u64) -> Result<u32, Halt> {
    u32::try_from(pair).map_err(|_| refused(BrowseCase::Unreadable))
}

/// 二つの語の 64 ビットの値。
fn quad(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

/// 番地 `address` の BROWSEINFO。
///
/// # 契約
/// - 拒む: 読めないか、4 GiB を超える番地は [`BrowseCase::Unreadable`]
/// - 後: 幅に合う欄 @test(sake::guests x64shbrowse::the_default_host_matches_windows)
pub(super) fn info(guest: &mut Guest<'_>, address: u32, word: Word) -> Result<Info, Halt> {
    match word {
        Word::Narrow => {
            let [owner, root, display, title, flags, callback, param] = words::<7>(guest, address)?;
            Ok(Info { owner, root, display, title, flags, callback, param: u64::from(param) })
        }
        Word::Wide => {
            let [owner, _, root, root_high, display, display_high, title, title_high, flags, _, callback, callback_high, param, param_high] = words::<14>(guest, address)?;
            Ok(Info {
                owner,
                root: low(quad(root, root_high))?,
                display: low(quad(display, display_high))?,
                title: low(quad(title, title_high))?,
                flags,
                callback: low(quad(callback, callback_high))?,
                param: quad(param, param_high),
            })
        }
    }
}

/// BROWSEINFO の iImage の位置。
pub(super) const fn image_at(word: Word) -> u32 {
    match word {
        Word::Narrow => 28,
        Word::Wide => 56,
    }
}

/// 木の知らせの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) from: u32,
    pub(super) id: u32,
    pub(super) code: u32,
}

/// 番地 `at` の NMHDR。
pub(super) fn header(guest: &mut Guest<'_>, at: u32, word: Word) -> Result<Notice, Halt> {
    Ok(match word {
        Word::Narrow => {
            let [from, id, code] = words::<3>(guest, at)?;
            Notice { from, id, code }
        }
        Word::Wide => {
            let [from, _, id, _, code] = words::<5>(guest, at)?;
            Notice { from, id, code }
        }
    })
}

/// 番地 `at` の NMTREEVIEWA の action と itemNew.lParam の下の 32 ビット。
pub(super) fn tree_notice(guest: &mut Guest<'_>, at: u32, word: Word) -> Result<(u32, u32), Halt> {
    let (action_at, param_at) = match word {
        Word::Narrow => (12, 92),
        Word::Wide => (24, 136),
    };
    let [action] = words::<1>(guest, at.wrapping_add(action_at))?;
    let [param] = words::<1>(guest, at.wrapping_add(param_at))?;
    Ok((action, param))
}

/// 挿し込む項目の親。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Parent {
    /// TVI_ROOT。
    Root,
    /// 木の項目。
    Item(u32),
}

/// TVI_ROOT。番地の幅の値では符号を広げる。
const ROOT: i32 = -0x1_0000;
/// TVI_LAST。
const LAST: i32 = -0xFFFE;
/// TVIF_TEXT・IMAGE・PARAM・SELECTEDIMAGE・CHILDREN。
const MASK: u32 = 0x67;

/// TVINSERTSTRUCTA のバイトと、その中の pszText の位置。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) bytes: Vec<u8>,
    pub(super) text_at: u32,
}

/// TVINSERTSTRUCTA の欄。pszText は 0。画像は `image`、lParam は `param`。
pub(super) fn record(parent: Parent, image: u32, expandable: bool, param: u32, word: Word) -> Record {
    let handle = |value: i64| -> Vec<u8> {
        match word {
            Word::Narrow => value.to_le_bytes().into_iter().take(4).collect(),
            Word::Wide => value.to_le_bytes().to_vec(),
        }
    };
    let parent = match parent {
        Parent::Root => handle(i64::from(ROOT)),
        Parent::Item(item) => handle(i64::from(item)),
    };
    let mut bytes = parent;
    bytes.extend(handle(i64::from(LAST)));
    let pad: &[u8] = match word {
        Word::Narrow => &[],
        Word::Wide => &[0; 4],
    };
    // mask、(詰め物)、hItem、state、stateMask、pszText、cchTextMax、iImage、iSelectedImage、cChildren、lParam。
    bytes.extend_from_slice(&MASK.to_le_bytes());
    bytes.extend_from_slice(pad);
    bytes.extend(handle(0));
    bytes.extend_from_slice(&[0; 8]);
    let text_at = match word {
        Word::Narrow => 24,
        Word::Wide => 40,
    };
    bytes.extend(handle(0));
    for value in [0, image, image, u32::from(expandable)] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend(handle(i64::from(param)));
    Record { bytes, text_at }
}

/// 番地 `at` に番地の幅の番地 `value` を書く。
pub(super) fn write_pointer(guest: &mut Guest<'_>, at: u32, value: u32, word: Word) -> Result<(), Halt> {
    let bytes = u64::from(value).to_le_bytes();
    let taken = match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    };
    guest.write(Va::new(at), bytes.get(..taken).ok_or(Halt::Broken(sake_core::end::Broken::State("番地の幅")))?)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_record_has_the_size_of_its_width(item in any::<u32>(), image in 0_u32..8, param in any::<u32>(), expandable in any::<bool>()) {
            let narrow = record(Parent::Item(item), image, expandable, param, Word::Narrow);
            let wide = record(Parent::Item(item), image, expandable, param, Word::Wide);
            prop_assert_eq!(narrow.bytes.len(), 48);
            prop_assert_eq!(wide.bytes.len(), 72);
            prop_assert_eq!(&narrow.bytes[44..], &param.to_le_bytes()[..]);
            prop_assert_eq!(&wide.bytes[64..68], &param.to_le_bytes()[..]);
            prop_assert_eq!(&wide.bytes[0..4], &item.to_le_bytes()[..]);
        }

        #[test]
        fn the_root_is_sign_extended(param in any::<u32>()) {
            let wide = record(Parent::Root, 3, false, param, Word::Wide);
            prop_assert_eq!(&wide.bytes[0..8], &(-0x1_0000_i64).to_le_bytes()[..]);
            prop_assert_eq!(&wide.bytes[8..16], &(-0xFFFE_i64).to_le_bytes()[..]);
        }
    }
}
