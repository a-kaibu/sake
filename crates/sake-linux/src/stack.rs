//! 最初のスタックの内容: 引数、環境、補助ベクトル (auxv)。
//!
//! 番地の無作為化を切った Linux (`setarch -R`) と同じ並びに置く。高い方から、実行ファイルの名前、環境、引数の文字列、
//! CPU の名前、16 バイトの乱数、その下の 16 バイトの境から、引数の数・引数の番地・環境の番地・auxv が並ぶ。

use std::ffi::CStr;

use sake::guest::{Va, len64};

use crate::elf::{Image, PROGRAM_HEADER};

/// 使う人の識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// ユーザー (実と実効は同じ)。
    pub user: u32,
    /// グループ (実と実効は同じ)。
    pub group: u32,
    /// プロセスの番号。
    pub process: u32,
    /// 親のプロセスの番号。
    pub parent: u32,
}

/// スタックに渡すもの。
#[derive(Clone, Copy, Debug)]
pub struct Contents<'a> {
    /// 実行ファイルの名前 (AT_EXECFN)。
    pub path: &'a CStr,
    /// 引数 (先頭はプログラムの名前)。
    pub arguments: &'a [&'a CStr],
    /// 環境。
    pub environment: &'a [&'a CStr],
    /// 使う人。
    pub identity: Identity,
}

/// 作ったスタック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 最初の ESP。`bytes` はここからスタックの終わりまで。
    pub pointer: Va,
    /// 文字列の最も低い番地 (最初に対応づける大きさはここから決まる)。
    pub strings: Va,
    /// 内容。
    pub bytes: Vec<u8>,
}

/// スタックの終わりに Linux が空けるバイト数 (64 ビットのカーネルのポインタ一つ)。
const TOP_GAP: usize = 8;
/// CPU の名前 (AT_PLATFORM)。
const PLATFORM: &CStr = c"i686";
/// 一つの文字列の長さの上限 (終わりの 0 を含む。MAX_ARG_STRLEN)。
const STRING_LIMIT: usize = 32 * 4096;
/// 文字列とその番地に使える合計 (スタックの上限 8 MiB の 4 分の 1)。
const TOTAL_LIMIT: u64 = 2 * 1024 * 1024;
/// 合計に数える、番地一つの大きさ (64 ビットのカーネルのポインタ)。
const POINTER_COST: u64 = 8;
/// 時刻の刻み (AT_CLKTCK)。
const CLOCK_TICKS: u32 = 100;

/// auxv の番号。
#[derive(Clone, Copy)]
enum Aux {
    Null,
    Phdr,
    Phent,
    Phnum,
    Pagesz,
    Base,
    Flags,
    Entry,
    Uid,
    Euid,
    Gid,
    Egid,
    Platform,
    Hwcap,
    Clktck,
    Secure,
    Random,
    Hwcap2,
    Execfn,
}

impl Aux {
    /// # 契約
    /// - 後: Linux の AT_* の数値
    #[flux_rs::spec(fn(Self) -> u32{v: v <= 31})]
    const fn number(self) -> u32 {
        match self {
            Aux::Null => 0,
            Aux::Phdr => 3,
            Aux::Phent => 4,
            Aux::Phnum => 5,
            Aux::Pagesz => 6,
            Aux::Base => 7,
            Aux::Flags => 8,
            Aux::Entry => 9,
            Aux::Uid => 11,
            Aux::Euid => 12,
            Aux::Gid => 13,
            Aux::Egid => 14,
            Aux::Platform => 15,
            Aux::Hwcap => 16,
            Aux::Clktck => 17,
            Aux::Secure => 23,
            Aux::Random => 25,
            Aux::Hwcap2 => 26,
            Aux::Execfn => 31,
        }
    }
}

/// 高い番地から低い番地へ積む列。`bytes` は逆順に持つ。
struct Down {
    top: u32,
    reversed: Vec<u8>,
}

impl Down {
    /// 次に積む所の番地。
    ///
    /// # 契約
    /// - 拒む: 番地 0 より下なら `None`
    /// - 後: 積んだものの最も低い番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (スタックの終わりから引くだけ)
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    fn at(&self) -> Option<u32> {
        self.top.checked_sub(u32::try_from(self.reversed.len()).ok()?)
    }

    /// `bytes` を積み、その番地を返す。
    ///
    /// # 契約
    /// - 拒む: 番地 0 より下へ出れば `None`
    /// - 後: `bytes` を積んだ番地
    /// - 変える: self.reversed
    /// - 失敗: 変えうる self.reversed — 積んだ後で番地が足りない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<u32>)]
    fn push(&mut self, bytes: &[u8]) -> Option<u32> {
        self.reversed.extend(bytes.iter().rev());
        self.at()
    }

    /// `at` まで 0 を積む。
    ///
    /// # 契約
    /// - 前: `at` は今の番地以下 @caller
    /// - 後: 次に積む所は `at`
    /// - 変える: self.reversed
    ///
    /// 篩型で絞らない: 番地はどの値でも (差だけ積む)
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn fill_to(&mut self, at: u32) {
        while self.at().is_some_and(|now| now > at) {
            self.reversed.push(0);
        }
    }
}

/// 終わりが `top` の、イメージ `image` の最初のスタック。`features` は CPU の機能の語 (CPUID の番号 1 の EDX)、`random` は AT_RANDOM の指す 16 バイト。
///
/// # 契約
/// - 拒む: 文字列が一つの上限か合計の上限を超えれば `None` @test(sake-linux stack::tests::too_long_arguments_are_refused)
/// - 後: ESP は 16 の倍数で、そこに引数の数、引数の番地、0、環境の番地、0、auxv が並び、番地は同じ内容の中の文字列を指す @test(sake-linux stack::tests::the_stack_reads_back_what_was_given) @test(sort_orders_like_linux)
///
/// 篩型で絞らない: 番地はどの値でも (スタックの終わりから引くだけ)
#[must_use]
#[flux_rs::spec(fn(u32, &Image, Contents, u32, [u8; 16]) -> Option<Stack>)]
pub fn initial(top: u32, image: &Image, contents: Contents<'_>, features: u32, random: [u8; 16]) -> Option<Stack> {
    let Contents { path, arguments, environment, identity } = contents;
    let mut total = 0u64;
    for text in arguments.iter().chain(environment) {
        let len = text.to_bytes_with_nul().len();
        if len > STRING_LIMIT {
            return None;
        }
        total = total.saturating_add(len64(len)).saturating_add(POINTER_COST);
    }
    if total > TOTAL_LIMIT || path.to_bytes_with_nul().len() > STRING_LIMIT {
        return None;
    }
    let mut down = Down { top, reversed: Vec::new() };
    down.push(&[0; TOP_GAP])?;
    let name = down.push(path.to_bytes_with_nul())?;
    let mut environment_at: Vec<u32> = environment.iter().rev().map(|text| down.push(text.to_bytes_with_nul())).collect::<Option<_>>()?;
    environment_at.reverse();
    let mut arguments_at: Vec<u32> = arguments.iter().rev().map(|text| down.push(text.to_bytes_with_nul())).collect::<Option<_>>()?;
    arguments_at.reverse();
    let strings = down.at()?;
    down.fill_to(strings & !15);
    let platform = down.push(PLATFORM.to_bytes_with_nul())?;
    let random = down.push(&random)?;
    let auxiliary = [
        (Aux::Hwcap, features),
        (Aux::Pagesz, sake::guest::PAGE),
        (Aux::Clktck, CLOCK_TICKS),
        (Aux::Phdr, image.headers.get()),
        (Aux::Phent, u32::from(PROGRAM_HEADER)),
        (Aux::Phnum, u32::from(image.header_count)),
        (Aux::Base, 0),
        (Aux::Flags, 0),
        (Aux::Entry, image.entry.get()),
        (Aux::Uid, identity.user),
        (Aux::Euid, identity.user),
        (Aux::Gid, identity.group),
        (Aux::Egid, identity.group),
        (Aux::Secure, 0),
        (Aux::Random, random),
        (Aux::Hwcap2, 0),
        (Aux::Execfn, name),
        (Aux::Platform, platform),
        (Aux::Null, 0),
    ];
    let mut words = vec![u32::try_from(arguments.len()).ok()?];
    words.extend(arguments_at);
    words.push(0);
    words.extend(environment_at);
    words.push(0);
    words.extend(auxiliary.iter().flat_map(|(kind, value)| [kind.number(), *value]));
    let table = sake::guest::le_bytes(&words);
    let pointer = down.at()?.checked_sub(u32::try_from(table.len()).ok()?)? & !15;
    down.fill_to(pointer.checked_add(u32::try_from(table.len()).ok()?)?);
    down.push(&table)?;
    let mut bytes = down.reversed;
    bytes.reverse();
    Some(Stack { pointer: Va::new(pointer), strings: Va::new(strings), bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::StackMark;
    use proptest::prelude::*;

    const TOP: u32 = 0xFFFF_E000;

    fn image() -> Image {
        Image { entry: Va::new(0x0804_9000), headers: Va::new(0x0804_8034), header_count: 3, segments: Vec::new(), end: Va::new(0), stack: StackMark::Data }
    }

    fn contents<'a>(arguments: &'a [&'a CStr], environment: &'a [&'a CStr]) -> Contents<'a> {
        Contents { path: c"/bin/x", arguments, environment, identity: Identity { user: 1, group: 2, process: 3, parent: 4 } }
    }

    /// `at` の語と、`at` の文字列を読む道具。
    fn word(stack: &Stack, at: u32) -> u32 {
        let from = usize::try_from(at.wrapping_sub(stack.pointer.get())).unwrap();
        u32::from_le_bytes(*stack.bytes[from..].first_chunk().unwrap())
    }

    fn text(stack: &Stack, at: u32) -> &CStr {
        CStr::from_bytes_until_nul(&stack.bytes[usize::try_from(at.wrapping_sub(stack.pointer.get())).unwrap()..]).unwrap()
    }

    proptest! {
        #[test]
        fn the_stack_reads_back_what_was_given(arguments in proptest::collection::vec("[a-z]{0,20}", 0..6), environment in proptest::collection::vec("[A-Z]{1,9}=[a-z]{0,9}", 0..6)) {
            let own = |texts: &[String]| texts.iter().map(|text| std::ffi::CString::new(text.as_str()).unwrap()).collect::<Vec<_>>();
            let (arguments, environment) = (own(&arguments), own(&environment));
            let arguments: Vec<&CStr> = arguments.iter().map(AsRef::as_ref).collect();
            let environment: Vec<&CStr> = environment.iter().map(AsRef::as_ref).collect();
            let stack = initial(TOP, &image(), contents(&arguments, &environment), 0x1234, [7; 16]).unwrap();
            prop_assert_eq!(stack.pointer.get() % 16, 0);
            prop_assert_eq!(usize::try_from(TOP.wrapping_sub(stack.pointer.get())).unwrap(), stack.bytes.len());
            let mut at = stack.pointer.get();
            let mut next = || { let value = word(&stack, at); at = at.wrapping_add(4); value };
            prop_assert_eq!(usize::try_from(next()).unwrap(), arguments.len());
            for list in [&arguments, &environment] {
                for wanted in list {
                    prop_assert_eq!(text(&stack, next()), *wanted);
                }
                prop_assert_eq!(next(), 0);
            }
            let mut auxiliary = std::collections::BTreeMap::new();
            loop {
                let (kind, value) = (next(), next());
                if kind == 0 { break; }
                prop_assert!(auxiliary.insert(kind, value).is_none());
            }
            prop_assert_eq!(text(&stack, auxiliary[&31]), c"/bin/x");
            prop_assert_eq!(text(&stack, auxiliary[&15]), c"i686");
            prop_assert_eq!((auxiliary[&3], auxiliary[&5], auxiliary[&9], auxiliary[&11], auxiliary[&13], auxiliary[&16]), (0x0804_8034, 3, 0x0804_9000, 1, 2, 0x1234));
            prop_assert_eq!(word(&stack, auxiliary[&25]), 0x0707_0707);
        }
    }

    #[test]
    fn too_long_arguments_are_refused() {
        let longest = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 1]).unwrap();
        let longer = std::ffi::CString::new(vec![b'a'; STRING_LIMIT]).unwrap();
        assert!(initial(TOP, &image(), contents(&[&longest], &[]), 0, [7; 16]).is_some());
        assert!(initial(TOP, &image(), contents(&[&longer], &[]), 0, [7; 16]).is_none());
        assert!(initial(TOP, &image(), contents(&vec![longest.as_c_str(); 15], &[]), 0, [7; 16]).is_some());
        assert!(initial(TOP, &image(), contents(&vec![longest.as_c_str(); 16], &[]), 0, [7; 16]).is_none());
    }
}
