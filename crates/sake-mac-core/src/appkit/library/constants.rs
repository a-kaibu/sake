//! 取り込む変数 (定数の文字列を指す) と、その定数の文字列。

use super::page::{CONSTANT_STRINGS, CONSTANTS};

/// 8 ビットの文字の定数の文字列の旗 (clang が作るもの)。
const CONSTANT_FLAGS: u64 = 0x07C8;

/// 変数の名前と中身。始めの二つは実行ループのモード。
pub(super) const TAKEN: [(&[u8], &[u8]); 48] = [
    (b"_NSDefaultRunLoopMode", b"kCFRunLoopDefaultMode"),
    (b"_NSRunLoopCommonModes", b"kCFRunLoopCommonModes"),
    (b"_NSWindowDidEnterFullScreenNotification", b"NSWindowDidEnterFullScreenNotification"),
    (b"_NSWindowDidExitFullScreenNotification", b"NSWindowDidExitFullScreenNotification"),
    (b"_NSWindowDidMoveNotification", b"NSWindowDidMoveNotification"),
    (b"_NSWindowDidResizeNotification", b"NSWindowDidResizeNotification"),
    (b"_NSWindowDidMiniaturizeNotification", b"NSWindowDidMiniaturizeNotification"),
    (b"_NSWindowDidDeminiaturizeNotification", b"NSWindowDidDeminiaturizeNotification"),
    (b"_NSForegroundColorAttributeName", b"NSColor"),
    (b"_NSApplicationDidUpdateNotification", b"NSApplicationDidUpdateNotification"),
    (b"_NSControlTextDidBeginEditingNotification", b"NSControlTextDidBeginEditingNotification"),
    (b"_NSControlTextDidEndEditingNotification", b"NSControlTextDidEndEditingNotification"),
    (b"_NSDeviceRGBColorSpace", b"NSDeviceRGBColorSpace"),
    (b"_NSEventTrackingRunLoopMode", b"NSEventTrackingRunLoopMode"),
    (b"_NSFileSystemFileNumber", b"NSFileSystemFileNumber"),
    (b"_NSFilenamesPboardType", b"NSFilenamesPboardType"),
    (b"_NSFontAttributeName", b"NSFont"),
    (b"_NSLocalizedDescriptionKey", b"NSLocalizedDescription"),
    (b"_NSModalPanelRunLoopMode", b"NSModalPanelRunLoopMode"),
    (b"_NSStringPboardType", b"NSStringPboardType"),
    (b"_NSTextDidBeginEditingNotification", b"NSTextDidBeginEditingNotification"),
    (b"_NSTextDidEndEditingNotification", b"NSTextDidEndEditingNotification"),
    (b"_NSToolbarFlexibleSpaceItemIdentifier", b"NSToolbarFlexibleSpaceItem"),
    (b"_NSToolbarSeparatorItemIdentifier", b"NSToolbarSeparatorItem"),
    (b"_NSToolbarSpaceItemIdentifier", b"NSToolbarSpaceItem"),
    (b"_NSURLContentAccessDateKey", b"NSURLContentAccessDateKey"),
    (b"_NSURLContentModificationDateKey", b"NSURLContentModificationDateKey"),
    (b"_NSURLCreationDateKey", b"NSURLCreationDateKey"),
    (b"_NSURLIsDirectoryKey", b"NSURLIsDirectoryKey"),
    (b"_NSURLIsPackageKey", b"NSURLIsPackageKey"),
    (b"_NSURLLinkCountKey", b"NSURLLinkCountKey"),
    (b"_NSURLNameKey", b"NSURLNameKey"),
    (b"_NSURLParentDirectoryURLKey", b"NSURLParentDirectoryURLKey"),
    (b"_NSURLTotalFileAllocatedSizeKey", b"NSURLTotalFileAllocatedSizeKey"),
    (b"_NSURLTotalFileSizeKey", b"NSURLTotalFileSizeKey"),
    (b"_NSURLVolumeAvailableCapacityKey", b"NSURLVolumeAvailableCapacityKey"),
    (b"_NSURLVolumeTotalCapacityKey", b"NSURLVolumeTotalCapacityKey"),
    (b"_NSURLVolumeURLKey", b"NSURLVolumeURLKey"),
    (b"_NSWindowDidBecomeKeyNotification", b"NSWindowDidBecomeKeyNotification"),
    (b"_NSWindowDidBecomeMainNotification", b"NSWindowDidBecomeMainNotification"),
    (b"_NSWindowDidResignKeyNotification", b"NSWindowDidResignKeyNotification"),
    (b"_NSWindowDidResignMainNotification", b"NSWindowDidResignMainNotification"),
    (b"_NSWindowWillCloseNotification", b"NSWindowWillCloseNotification"),
    (b"_NSWorkspaceRecycleOperation", b"recycle"),
    // (CoreServices と Security の定数。AppKit を読み込む実行ファイルが取り込む)
    (b"_kUTTagClassFilenameExtension", b"public.filename-extension"),
    (b"_kUTTypeConformsToKey", b"UTTypeConformsTo"),
    (b"_kUTTypeDescriptionKey", b"UTTypeDescription"),
    (b"_kSecCodeInfoEntitlementsDict", b"entitlements-dict"),
];

/// 文字列でない変数の名前と中身。`kCFAllocatorDefault` は NULL、`kCFCoreFoundationVersionNumber` は macOS 26 の値。
pub(super) const WORDS: [(&[u8], u64); 2] = [(b"_kCFAllocatorDefault", 0), (b"_kCFCoreFoundationVersionNumber", 5026.60_f64.to_bits())];

/// データの頁の番地と、定数の文字列のクラス。
#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub(super) base: u64,
    pub(super) strings: u64,
}

/// 書いた結果。
pub(super) struct Written {
    /// 取り込める名前と、変数の番地。
    pub(super) symbols: Vec<(&'static [u8], u64)>,
    /// 実行ループのモードの定数の文字列の番地。
    pub(super) modes: [u64; 2],
}

/// 変数と定数の文字列を `data` に書く。`data` は名前の位置まで確保してあること。
pub(super) fn write(data: &mut Vec<u8>, placed: Placed) -> Written {
    let at = |offset: usize| placed.base.wrapping_add(sake_num::len64(offset));
    let mut symbols = Vec::new();
    let mut modes = [0; 2];
    for (number, (symbol, text)) in TAKEN.into_iter().enumerate() {
        let variable = CONSTANTS.saturating_add(number.saturating_mul(8));
        let string = CONSTANT_STRINGS.saturating_add(number.saturating_mul(32));
        let characters = at(data.len());
        data.extend_from_slice(text);
        data.push(0);
        // 定数の文字列: isa、旗 (8 ビットの文字)、文字の番地、長さ
        let words = [placed.strings, CONSTANT_FLAGS, characters, sake_num::len64(text.len())];
        for (word, offset) in words.into_iter().zip((string..).step_by(8)) {
            put(data, offset, word);
        }
        put(data, variable, at(string));
        if let Some(mode) = modes.get_mut(number) {
            *mode = at(string);
        }
        symbols.push((symbol, at(variable)));
    }
    for (symbol, word) in WORDS {
        let here = data.len();
        data.extend_from_slice(&word.to_le_bytes());
        symbols.push((symbol, at(here)));
    }
    Written { symbols, modes }
}

fn put(data: &mut [u8], offset: usize, word: u64) {
    if let Some(slot) = data.get_mut(offset..offset.saturating_add(8)) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}
