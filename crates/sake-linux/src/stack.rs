//! 最初のスタックの内容: 引数、環境、補助ベクトル (auxv)。
//!
//! 番地の無作為化を切った Linux (`setarch -R`) と同じ並びに置く。高い方から、実行ファイルの名前、環境、引数の文字列、
//! CPU の名前、16 バイトの乱数、その下の 16 バイトの境から、引数の数・引数の番地・環境の番地・auxv が並ぶ。

use std::ffi::CStr;

use kome::AddrWidth;
use sake::guest::{le_bytes, len64};

use crate::abi::Abi;
use crate::elf::{Image, program_header_len};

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
    /// AT_RANDOM の指す 16 バイト。
    pub random: [u8; 16],
}

/// 作ったスタック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 最初のスタックポインタ。`bytes` はここからスタックの終わりまで。
    pub pointer: u64,
    /// 文字列の最も低い番地 (最初に対応づける大きさはここから決まる)。
    pub strings: u64,
    /// 内容。
    pub bytes: Vec<u8>,
}

/// スタックの終わりに Linux が空けるバイト数 (64 ビットのカーネルのポインタ一つ)。
const TOP_GAP: usize = 8;
/// 一つの文字列の長さの上限 (終わりの 0 を含む。MAX_ARG_STRLEN)。
const STRING_LIMIT: usize = 32 * 4096;
/// 文字列とその番地に使える合計 (スタックの上限 8 MiB の 4 分の 1)。
const TOTAL_LIMIT: u64 = 2 * 1024 * 1024;
/// 合計に数える、番地一つの大きさ (64 ビットのカーネルのポインタ)。
const POINTER_COST: u64 = 8;
/// 時刻の刻み (AT_CLKTCK)。
const CLOCK_TICKS: u64 = 100;
/// 浮動小数点と SIMD のレジスタだけを積む Arm64 のシグナルの処理に要る、スタックのバイト数 (AT_MINSIGSTKSZ)。
const ARM64_SIGNAL_STACK: u64 = 4720;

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
    Minsigstksz,
}

impl Aux {
    /// # 契約
    /// - 後: Linux の AT_* の数値
    #[flux_rs::spec(fn(Self) -> u32{v: v <= 51})]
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
            Aux::Minsigstksz => 51,
        }
    }
}

/// 高い番地から低い番地へ積む列。`bytes` は逆順に持つ。
struct Down {
    top: u64,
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
    #[flux_rs::spec(fn(&Self) -> Option<u64>)]
    fn at(&self) -> Option<u64> {
        self.top.checked_sub(len64(self.reversed.len()))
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
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<u64>)]
    fn push(&mut self, bytes: &[u8]) -> Option<u64> {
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
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn fill_to(&mut self, at: u64) {
        while self.at().is_some_and(|now| now > at) {
            self.reversed.push(0);
        }
    }
}

/// `words` の、幅 `width` の語の並び。
///
/// # 契約
/// - 拒む: 幅に収まらない語があれば `None`
/// - 後: 下の桁から並べたバイト列 @test(sake-linux stack::tests::the_stack_reads_back_what_was_given)
///
/// 篩型で絞らない: 語はどの値でも (収まるかを確かめる)
#[flux_rs::spec(fn(&[u64], AddrWidth) -> Option<Vec<u8>>)]
fn encode(words: &[u64], width: AddrWidth) -> Option<Vec<u8>> {
    match width {
        AddrWidth::Bits32 => words.iter().map(|word| u32::try_from(*word).ok()).collect::<Option<Vec<u32>>>().map(|words| le_bytes(&words)),
        AddrWidth::Bits64 => Some(le_bytes(words)),
    }
}

/// `abi` のプロセスの、イメージ `image` の最初のスタック。`features` は CPU の機能の語 (AT_HWCAP。i386 では CPUID の番号 1 の EDX)。
///
/// # 契約
/// - 拒む: 文字列が一つの上限か合計の上限を超えれば `None` @test(sake-linux stack::tests::too_long_arguments_are_refused)
/// - 後: スタックポインタは 16 の倍数で、そこに引数の数、引数の番地、0、環境の番地、0、auxv が並び、番地は同じ内容の中の文字列を指す @test(sake-linux stack::tests::the_stack_reads_back_what_was_given) @test(sort_orders_like_linux)
///
/// 篩型で絞らない: 番地はどの値でも (スタックの終わりから引くだけ)
#[must_use]
#[flux_rs::spec(fn(Abi, &Image, Contents, u64) -> Option<Stack>)]
pub fn initial(abi: Abi, image: &Image, contents: Contents<'_>, features: u64) -> Option<Stack> {
    let Contents { path, arguments, environment, identity, random } = contents;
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
    let mut down = Down { top: abi.task_end(), reversed: Vec::new() };
    down.push(&[0; TOP_GAP])?;
    let name = down.push(path.to_bytes_with_nul())?;
    let mut environment_at: Vec<u64> = environment.iter().rev().map(|text| down.push(text.to_bytes_with_nul())).collect::<Option<_>>()?;
    environment_at.reverse();
    let mut arguments_at: Vec<u64> = arguments.iter().rev().map(|text| down.push(text.to_bytes_with_nul())).collect::<Option<_>>()?;
    arguments_at.reverse();
    let strings = down.at()?;
    down.fill_to(strings & !15);
    let platform = down.push(abi.platform().to_bytes_with_nul())?;
    let random = down.push(&random)?;
    let arch: &[(Aux, u64)] = match abi {
        Abi::I386 => &[],
        Abi::Arm64 => &[(Aux::Minsigstksz, ARM64_SIGNAL_STACK)],
    };
    let common = [
        (Aux::Hwcap, features),
        (Aux::Pagesz, u64::from(sake::guest::PAGE)),
        (Aux::Clktck, CLOCK_TICKS),
        (Aux::Phdr, image.headers),
        (Aux::Phent, u64::from(program_header_len(abi.width()))),
        (Aux::Phnum, u64::from(image.header_count)),
        (Aux::Base, 0),
        (Aux::Flags, 0),
        (Aux::Entry, image.entry),
        (Aux::Uid, u64::from(identity.user)),
        (Aux::Euid, u64::from(identity.user)),
        (Aux::Gid, u64::from(identity.group)),
        (Aux::Egid, u64::from(identity.group)),
        (Aux::Secure, 0),
        (Aux::Random, random),
        (Aux::Hwcap2, 0),
        (Aux::Execfn, name),
        (Aux::Platform, platform),
        (Aux::Null, 0),
    ];
    let mut words = vec![len64(arguments.len())];
    words.extend(arguments_at);
    words.push(0);
    words.extend(environment_at);
    words.push(0);
    words.extend(arch.iter().chain(&common).flat_map(|(kind, value)| [u64::from(kind.number()), *value]));
    let table = encode(&words, abi.width())?;
    let pointer = down.at()?.checked_sub(len64(table.len()))? & !15;
    down.fill_to(pointer.checked_add(len64(table.len()))?);
    down.push(&table)?;
    let mut bytes = down.reversed;
    bytes.reverse();
    Some(Stack { pointer, strings, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::StackMark;
    use proptest::prelude::*;

    fn image() -> Image {
        Image { entry: 0x0804_9000, headers: 0x0804_8034, header_count: 3, segments: Vec::new(), end: 0, stack: StackMark::Data }
    }

    fn contents<'a>(arguments: &'a [&'a CStr], environment: &'a [&'a CStr]) -> Contents<'a> {
        Contents { path: c"/bin/x", arguments, environment, identity: Identity { user: 1, group: 2, process: 3, parent: 4 }, random: [7; 16] }
    }

    /// `at` の語と、`at` の文字列を読む道具。
    fn word(abi: Abi, stack: &Stack, at: u64) -> u64 {
        let from = &stack.bytes[usize::try_from(at.strict_sub(stack.pointer)).unwrap()..];
        match abi.width() {
            AddrWidth::Bits32 => u64::from(u32::from_le_bytes(*from.first_chunk().unwrap())),
            AddrWidth::Bits64 => u64::from_le_bytes(*from.first_chunk().unwrap()),
        }
    }

    fn text(stack: &Stack, at: u64) -> &CStr {
        CStr::from_bytes_until_nul(&stack.bytes[usize::try_from(at.strict_sub(stack.pointer)).unwrap()..]).unwrap()
    }

    proptest! {
        #[test]
        fn the_stack_reads_back_what_was_given(arguments in proptest::collection::vec("[a-z]{0,20}", 0..6), environment in proptest::collection::vec("[A-Z]{1,9}=[a-z]{0,9}", 0..6), abi in prop::sample::select(vec![Abi::I386, Abi::Arm64])) {
            let own = |texts: &[String]| texts.iter().map(|text| std::ffi::CString::new(text.as_str()).unwrap()).collect::<Vec<_>>();
            let (arguments, environment) = (own(&arguments), own(&environment));
            let arguments: Vec<&CStr> = arguments.iter().map(AsRef::as_ref).collect();
            let environment: Vec<&CStr> = environment.iter().map(AsRef::as_ref).collect();
            let stack = initial(abi, &image(), contents(&arguments, &environment), 0x1234).unwrap();
            prop_assert_eq!(stack.pointer % 16, 0);
            prop_assert_eq!(usize::try_from(abi.task_end().strict_sub(stack.pointer)).unwrap(), stack.bytes.len());
            let mut at = stack.pointer;
            let mut next = || { let value = word(abi, &stack, at); at = at.strict_add(if abi == Abi::I386 { 4 } else { 8 }); value };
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
            prop_assert_eq!(text(&stack, auxiliary[&15]), abi.platform());
            prop_assert_eq!((auxiliary[&3], auxiliary[&5], auxiliary[&9], auxiliary[&11], auxiliary[&13], auxiliary[&16]), (0x0804_8034, 3, 0x0804_9000, 1, 2, 0x1234));
            prop_assert_eq!(word(abi, &stack, auxiliary[&25]) & 0xFFFF_FFFF, 0x0707_0707);
            prop_assert_eq!((auxiliary[&4], auxiliary.get(&51).copied()), if abi == Abi::I386 { (32, None) } else { (56, Some(4720)) });
        }
    }

    #[test]
    fn too_long_arguments_are_refused() {
        let longest = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 1]).unwrap();
        let longer = std::ffi::CString::new(vec![b'a'; STRING_LIMIT]).unwrap();
        assert!(initial(Abi::Arm64, &image(), contents(&[&longest], &[]), 0).is_some());
        assert!(initial(Abi::Arm64, &image(), contents(&[&longer], &[]), 0).is_none());
        assert!(initial(Abi::Arm64, &image(), contents(&vec![longest.as_c_str(); 15], &[]), 0).is_some());
        assert!(initial(Abi::Arm64, &image(), contents(&vec![longest.as_c_str(); 16], &[]), 0).is_none());
    }
}
