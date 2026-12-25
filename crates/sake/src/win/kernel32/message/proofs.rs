//! システムのメッセージの旗・言語・置く分の決め方の、全ての値についての性質。文の表と Windows 実機との照合は
//! guest/formatmsg.c の縦断試験と message/tests.rs。

use super::{Chosen, Ending, Language, Placed, cut_on_single, given_of, language_of, narrow_placed, request_of, wide_placed};
use crate::run::CodePage;

/// 頼みは FROM_SYSTEM と IGNORE_INSERTS がある旗だけで、幅は 0 か 0xFF。
#[kani::proof]
#[kani::unwind(1)]
fn message_request_rules() {
    let flags: u32 = kani::any();
    match request_of(flags) {
        Some(request) => {
            assert!(flags & 0x1000 == 0x1000 && flags & 0x2200 != 0x2000);
            assert!(flags & !0x33FF == 0);
            assert_eq!(request.allocate, flags & 0x100 != 0);
            assert_eq!(request.ending == Ending::Space, flags & 0xFF == 0xFF);
            assert!(flags & 0xFF == 0 || flags & 0xFF == 0xFF);
        }
        None => assert!(flags & 0x1000 == 0 || flags & 0x2200 == 0x2000 || flags & !0x33FF != 0 || (flags & 0xFF != 0 && flags & 0xFF != 0xFF)),
    }
}

/// 英語は 0x409 か西欧の設定の既定、日本語は日本語の設定の既定か 0x411。
#[kani::proof]
#[kani::unwind(1)]
fn message_language_rules() {
    let requested: u32 = kani::any();
    let japanese: bool = kani::any();
    let code_page = if japanese { CodePage::Japanese } else { CodePage::Western };
    let default = requested == 0 || requested == 0x400;
    match language_of(requested, code_page) {
        Some(Chosen::Text(Language::Japanese)) => assert!(japanese && (default || requested == 0x411)),
        Some(Chosen::Text(Language::English)) => assert!(requested == 0x409 || (!japanese && default)),
        Some(Chosen::Missing) => assert!(!japanese && (requested == 0x411 || requested == 0x412 || requested == 0x804)),
        None => assert!(!default && requested != 0x409 && !(japanese && requested == 0x411) && !(!japanese && (requested == 0x411 || requested == 0x412 || requested == 0x804))),
    }
}

/// 全てを置くのは終わりの 0 まで入るときだけで、切るときは大きさ - 1 要素。A 版は W 版の長さに足りなければ何も置かない。
#[kani::proof]
#[kani::unwind(1)]
fn message_placement_rules() {
    let len: u32 = kani::any();
    let size: u32 = kani::any();
    match wide_placed(len, size) {
        Placed::All => assert!(size > len),
        Placed::Cut(kept) => assert!(size <= len && size != 0 && kept == size - 1),
        Placed::Nothing => assert!(size == 0),
    }
    let narrow: u32 = kani::any();
    kani::assume(narrow >= len);
    match narrow_placed(len, narrow, size) {
        Placed::All => assert!(size > narrow),
        Placed::Cut(kept) => assert!(size > len && size <= narrow && kept == size - 1),
        Placed::Nothing => assert!(size <= len),
    }
}

/// 切る所が文字の境で、そこの文字が一バイトのときだけ真 (4 バイトの全ての列)。
#[kani::proof]
#[kani::unwind(6)]
fn message_cut_rules() {
    let bytes: [u8; 4] = kani::any();
    let kept: usize = kani::any();
    kani::assume(kept <= 4);
    if cut_on_single(&bytes, kept) {
        assert!(kept < 4);
        assert!(!crate::win::kernel32::codepage::cp932::is_lead(bytes[kept]));
        if kept >= 1 {
            // 前の一バイトが先頭のバイトなら、その組は kept で終わらない (kept - 1 が二バイトの文字の始まりではない
            // か、kept - 2 から始まる組の後)。
            assert!(kept == 1 && !crate::win::kernel32::codepage::cp932::is_lead(bytes[0]) || kept >= 2);
        }
    }
}

/// 渡した文の頼みは、FROM_STRING と差し込み・並び・入れ物の三つの旗だけ。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn message_given_rules() {
    let flags: u32 = kani::any();
    match given_of(flags) {
        Some(given) => {
            let word = 0x400 | u32::from(given.allocate) << 8 | u32::from(given.raw) << 9 | u32::from(given.array) << 13;
            assert!(flags == word && request_of(flags).is_none());
        }
        None => assert!(flags & 0x400 == 0 || flags & !0x2700 != 0),
    }
}
