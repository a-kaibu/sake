//! 最初のスタックの内容: 引数、環境、補助ベクトル (auxv)。
//!
//! 番地の無作為化を切った Linux (`setarch -R`) と同じ並びに置く。高い方から、実行ファイルの名前、環境、引数の文字列、
//! CPU の名前、16 バイトの乱数、その下の 16 バイトの境から、引数の数・引数の番地・環境の番地・auxv が並ぶ。

use std::ffi::CStr;

use sake_mem::guest::len64;

use crate::abi::Abi;
use crate::elf::program_header_len;

/// 置いたプログラムの始まり。番地は全て、置いた所のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// 始めに実行する番地 (動的リンカがあればその入口)。
    pub first: u64,
    /// 実行ファイルの入口 (AT_ENTRY)。
    pub entry: u64,
    /// 実行ファイルのプログラムヘッダの番地 (AT_PHDR)。
    pub headers: u64,
    /// プログラムヘッダの数 (AT_PHNUM)。
    pub header_count: u16,
    /// 動的リンカを置いた所 (AT_BASE。無ければ 0)。
    pub base: u64,
}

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
    /// プロセスグループの番号。
    pub process_group: u32,
    /// セッションの番号。
    pub session: u32,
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
    /// 最初のスタックポインタ。`bytes` はここからスタックの終わりまで。
    pub pointer: u64,
    /// 文字列の最も低い番地 (最初に対応づける大きさはここから決まる)。
    pub strings: u64,
    /// 引数の文字列の並びのバイト数 (終わりの 0 を含む)。`strings` から始まる。
    pub arguments: u64,
    /// 引数のすぐ上に続く、環境の文字列の並びのバイト数。
    pub environment: u64,
    /// 内容。
    pub bytes: Vec<u8>,
}

/// スタックの終わりに Linux が空けるバイト数 (64 ビットのカーネルのポインタ一つ)。
const TOP_GAP: usize = 8;
/// 一つの文字列の長さの上限 (終わりの 0 を含む。MAX_ARG_STRLEN)。
pub(crate) const STRING_LIMIT: usize = 32 * 4096;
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
    /// Linux の AT_* の数値。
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

/// 名前と引数と環境の文字列に、まだ使えるバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Room(u64);

impl Room {
    /// 引数が `arguments` 個、環境が `environment` 個のプロセスの、何も入れていない所。
    ///
    /// # 契約
    /// - 拒む: 番地だけで上限に達すれば `None`
    /// - 後: 上限から、番地の分を引いたバイト数。引数は、無くても一つに数える @test(running_programs_match_linux)
    ///
    /// 篩型で絞らない: 個数はどの値でも
    pub(crate) fn new(arguments: usize, environment: usize) -> Option<Room> {
        let pointers = len64(arguments.max(1)).saturating_add(len64(environment)).saturating_mul(POINTER_COST);
        TOTAL_LIMIT.checked_sub(pointers).filter(|left| *left > 0).map(Room)
    }

    /// 文字列 `text` を入れる。
    ///
    /// # 契約
    /// - 拒む: 一つの上限か、残りを超えれば `None`
    /// - 後: 終わりの 0 を含む長さだけ、残りが減る @test(sake-linux stack::tests::too_long_arguments_are_refused)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn take(&mut self, text: &CStr) -> Option<()> {
        let len = text.to_bytes_with_nul().len();
        self.0 = self.0.checked_sub(len64(len)).filter(|_| len <= STRING_LIMIT)?;
        Some(())
    }

    /// 入れた文字列 `text` を外す。
    ///
    /// # 契約
    /// - 前: `text` は入れてある @caller
    /// - 後: 終わりの 0 を含む長さだけ、残りが増える @test(running_programs_match_linux)
    /// - 変える: self
    pub(crate) fn give_back(&mut self, text: &CStr) {
        self.0 = self.0.saturating_add(len64(text.to_bytes_with_nul().len()));
    }

    /// `contents` の全ての文字列が収まるか。
    ///
    /// # 契約
    /// - 後: 名前と引数と環境が、一つずつの上限にも合計の上限にも収まれば真 @test(sake-linux stack::tests::too_long_arguments_are_refused)
    pub(crate) fn holds(contents: Contents<'_>) -> bool {
        let Contents { path, arguments, environment, .. } = contents;
        let mut texts = std::iter::once(&path).chain(environment).chain(arguments);
        Room::new(arguments.len(), environment.len()).is_some_and(|mut room| texts.all(|text| room.take(text).is_some()))
    }
}

/// 高い番地から低い番地へ積む列。`bytes` は逆順に持つ。
struct Down {
    top: u64,
    reversed: Vec<u8>,
}

impl Down {
    /// 次に積む所の番地。
    fn at(&self) -> Option<u64> {
        self.top.checked_sub(len64(self.reversed.len()))
    }

    /// `bytes` を積み、その番地を返す。
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<u64>)]
    fn push(&mut self, bytes: &[u8]) -> Option<u64> {
        self.reversed.extend(bytes.iter().rev());
        self.at()
    }

    /// `at` まで 0 を積む。
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn fill_to(&mut self, at: u64) {
        while self.at().is_some_and(|now| now > at) {
            self.reversed.push(0);
        }
    }
}

/// `abi` のプロセスの、置いたプログラム `start` の最初のスタック。`features` は CPU の機能の語 (AT_HWCAP。i386 では CPUID の番号 1 の EDX)、`random` は AT_RANDOM の指す 16 バイト。
///
/// # 契約
/// - 前: 文字列は [`Room`] に収まる @caller
/// - 拒む: 番地 0 より下へ出れば `None`
/// - 後: スタックポインタは 16 の倍数で、そこに引数の数、引数の番地、0、環境の番地、0、auxv が並び、番地は同じ内容の中の文字列を指す @test(sake-linux stack::tests::the_stack_reads_back_what_was_given) @test(sort_orders_like_linux)
///
/// 篩型で絞らない: 番地はどの値でも (スタックの終わりから引くだけ)
#[must_use]
pub fn initial(abi: Abi, start: Start, contents: Contents<'_>, features: u64, random: [u8; 16]) -> Option<Stack> {
    let Contents { path, arguments, environment, identity } = contents;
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
        (Aux::Pagesz, u64::from(sake_mem::guest::PAGE)),
        (Aux::Clktck, CLOCK_TICKS),
        (Aux::Phdr, start.headers),
        (Aux::Phent, u64::from(program_header_len(abi.width()))),
        (Aux::Phnum, u64::from(start.header_count)),
        (Aux::Base, start.base),
        (Aux::Flags, 0),
        (Aux::Entry, start.entry),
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
    let table = abi.encode(&words);
    let pointer = down.at()?.checked_sub(len64(table.len()))? & !15;
    down.fill_to(pointer.checked_add(len64(table.len()))?);
    down.push(&table)?;
    let mut bytes = down.reversed;
    bytes.reverse();
    let length = |texts: &[&CStr]| texts.iter().fold(0_u64, |sum, text| sum.saturating_add(len64(text.to_bytes_with_nul().len())));
    Some(Stack { pointer, strings, arguments: length(arguments), environment: length(environment), bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn started() -> Start {
        Start { first: 0xF7F0_0000, entry: 0x0804_9000, headers: 0x0804_8034, header_count: 3, base: 0xF7F0_0000 }
    }

    fn contents<'a>(arguments: &'a [&'a CStr], environment: &'a [&'a CStr]) -> Contents<'a> {
        Contents { path: c"/bin/x", arguments, environment, identity: Identity { user: 1, group: 2, process: 3, parent: 4, process_group: 4, session: 4 } }
    }

    /// `at` の語と、`at` の文字列を読む道具。
    fn word(abi: Abi, stack: &Stack, at: u64) -> u64 {
        let from = &stack.bytes[usize::try_from(at.strict_sub(stack.pointer)).unwrap()..];
        abi.decode(&from[..abi.word()])[0]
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
            let stack = initial(abi, started(), contents(&arguments, &environment), 0x1234, [7; 16]).unwrap();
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
            let mut auxiliary = sake_ordered::BTreeMap::new();
            loop {
                let (kind, value) = (next(), next());
                if kind == 0 { break; }
                prop_assert!(auxiliary.insert(kind, value).is_none());
            }
            let value = |kind: u64| auxiliary.get(&kind).copied().unwrap_or_default();
            prop_assert_eq!(text(&stack, value(31)), c"/bin/x");
            prop_assert_eq!(text(&stack, value(15)), abi.platform());
            prop_assert_eq!((value(3), value(5), value(7), value(9), value(11), value(13), value(16)), (0x0804_8034, 3, 0xF7F0_0000, 0x0804_9000, 1, 2, 0x1234));
            prop_assert_eq!(word(abi, &stack, value(25)) & 0xFFFF_FFFF, 0x0707_0707);
            prop_assert_eq!((value(4), auxiliary.get(&51).copied()), if abi == Abi::I386 { (32, None) } else { (56, Some(4720)) });
        }
    }

    #[test]
    fn too_long_arguments_are_refused() {
        let longest = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 1]).unwrap();
        let longer = std::ffi::CString::new(vec![b'a'; STRING_LIMIT]).unwrap();
        assert!(Room::holds(contents(&[&longest], &[])));
        assert!(!Room::holds(contents(&[&longer], &[])));
        assert!(Room::holds(contents(&vec![longest.as_c_str(); 15], &[])));
        assert!(!Room::holds(contents(&vec![longest.as_c_str(); 16], &[])));
        // 上限ちょうどまでと、1 バイト多いとき (引数 17 個の番地は 136 バイト、名前は 7 バイト)。
        let exact = |more: usize| {
            let path = contents(&[], &[]).path.to_bytes_with_nul().len();
            let last = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 17 * 8 - path - 2 + more]).unwrap();
            let mut arguments = vec![longest.as_c_str(); 15];
            arguments.extend([last.as_c_str(), c""]);
            Room::holds(contents(&arguments, &[]))
        };
        assert_eq!([exact(0), exact(1)], [true, false]);
    }
}
