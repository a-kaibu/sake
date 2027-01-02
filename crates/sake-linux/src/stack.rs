//! 最初のスタックの内容: 引数、環境、補助ベクトル (auxv)。
//!
//! 番地の無作為化を切った Linux (`setarch -R`) と同じ並びに置く。高い方から、実行ファイルの名前、環境、引数の文字列、
//! CPU の名前、16 バイトの乱数、その下の 16 バイトの境から、引数の数・引数の番地・環境の番地・auxv が並ぶ。

use std::ffi::CStr;

use sake_linux_core::limits::StackLimit;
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
    /// 内容の中の auxv の並び (`/proc/<番号>/auxv`)。終わりの AT_NULL の組を含む。
    pub auxiliary: Vec<u8>,
}

/// スタックの終わりに Linux が空けるバイト数 (64 ビットのカーネルのポインタ一つ)。
const TOP_GAP: usize = 8;
/// 一つの文字列の長さの上限 (終わりの 0 を含む。MAX_ARG_STRLEN)。
pub(crate) const STRING_LIMIT: usize = 32 * 4096;
/// 合計に数える、番地一つの大きさ (64 ビットのカーネルのポインタ)。
const POINTER_COST: u64 = 8;
/// 時刻の刻み (AT_CLKTCK)。
const CLOCK_TICKS: u64 = 100;
/// 浮動小数点と SIMD のレジスタだけを積む Arm64 のシグナルの処理に要る、スタックのバイト数 (AT_MINSIGSTKSZ)。
const ARM64_SIGNAL_STACK: u64 = 4720;
/// FXSAVE の像だけを持つ x86-64 の CPU のシグナルの処理に要る、スタックのバイト数 (AT_MINSIGSTKSZ)。
const X64_SIGNAL_STACK: u64 = 1040;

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
    pub(crate) fn new(arguments: usize, environment: usize, stack: StackLimit) -> Option<Room> {
        let pointers = len64(arguments.max(1)).saturating_add(len64(environment)).saturating_mul(POINTER_COST);
        stack.argument_bytes().checked_sub(pointers).filter(|left| *left > 0).map(Room)
    }

    /// 文字列 `text` を入れる。
    ///
    /// # 契約
    /// - 拒む: 一つの上限か、残りを超えれば `None`
    /// - 後: 終わりの 0 を含む長さだけ、残りが減る @test(sake-linux stack::tests::too_long_arguments_are_refused)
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
    pub(crate) fn give_back(&mut self, text: &CStr) {
        self.0 = self.0.saturating_add(len64(text.to_bytes_with_nul().len()));
    }

    /// `contents` の全ての文字列が収まるか。
    ///
    /// # 契約
    /// - 後: 名前と引数と環境が、一つずつの上限にも合計の上限にも収まれば真 @test(sake-linux stack::tests::too_long_arguments_are_refused)
    pub(crate) fn holds(contents: Contents<'_>, stack: StackLimit) -> bool {
        let Contents { path, arguments, environment, .. } = contents;
        let mut texts = std::iter::once(&path).chain(environment).chain(arguments);
        Room::new(arguments.len(), environment.len(), stack).is_some_and(|mut room| texts.all(|text| room.take(text).is_some()))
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
        Abi::X64 => &[(Aux::Minsigstksz, X64_SIGNAL_STACK)],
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
    let auxiliary: Vec<u64> = arch.iter().chain(&common).flat_map(|(kind, value)| [u64::from(kind.number()), *value]).collect();
    words.extend(&auxiliary);
    let table = abi.encode(&words);
    let pointer = down.at()?.checked_sub(len64(table.len()))? & !15;
    down.fill_to(pointer.checked_add(len64(table.len()))?);
    down.push(&table)?;
    let mut bytes = down.reversed;
    bytes.reverse();
    let length = |texts: &[&CStr]| texts.iter().fold(0_u64, |sum, text| sum.saturating_add(len64(text.to_bytes_with_nul().len())));
    Some(Stack { pointer, strings, arguments: length(arguments), environment: length(environment), bytes, auxiliary: saved(abi, &auxiliary) })
}

/// カーネルが `/proc/<番号>/auxv` に見せる auxv の並び。`auxiliary` は終わりの AT_NULL の組を含む。
///
/// 64 ビットのカーネルは、32 ビットのプロセスの並びも 64 ビットの語の組で終わりを探すので、16 バイトの境に揃えた組の後ろまで
/// (0 のまま) を見せる。
fn saved(abi: Abi, auxiliary: &[u64]) -> Vec<u8> {
    let mut bytes = abi.encode(auxiliary);
    if abi == Abi::I386 {
        let pairs = (auxiliary.len() / 2).saturating_sub(1);
        bytes.resize((pairs.saturating_add(pairs % 2).saturating_add(2)).saturating_mul(8), 0);
    }
    bytes
}

#[cfg(test)]
mod tests;
