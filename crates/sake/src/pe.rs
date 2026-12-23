//! PE の解析: ファイルのバイト列から、配置前のイメージを作る。32 ビットの PE32 と 64 ビットの PE32+ を同じコードで
//! 読み、違いは番地の幅の型 ([`Width`]) が持つ。
//!
//! ここはバイト列だけを見る。アドレス空間への配置、再配置の適用、import の解決は
//! [`crate::load`] が行う。壊れたファイル ([`PeError::Malformed`]・[`PeError::Truncated`]) と、
//! 正しいがこのローダの対応範囲に無いファイル ([`PeError::Unsupported`]) を区別する。

use std::rc::Rc;

use kome::{Access, Prot};

use crate::guest::{GRANULE, PAGE, align_up, host_len, len64};

mod exports;
mod resources;
mod seh;
mod unwind;
mod width;

pub use self::seh::Handlers;
pub use self::exports::{Export, Exports};
pub use self::resources::{Data, Key, Resources};
pub use self::unwind::Functions;
pub use self::width::{Marks, Place, Width};

/// 受け付けるイメージの大きさの上限。
pub const MAX_IMAGE: u32 = 0x1000_0000;
/// 受け付ける import の数の上限。
pub const MAX_IMPORTS: usize = 0x1_0000;
/// 受け付ける名前の長さの上限。
pub const MAX_NAME: usize = 256;

/// ファイルが途中で終わっていた場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// DOS ヘッダ。
    DosHeader,
    /// PE のシグネチャと COFF ヘッダ。
    CoffHeader,
    /// オプションヘッダ。
    OptionalHeader,
    /// セクションの表。
    SectionTable,
    /// ヘッダ全体 (`SizeOfHeaders`)。
    Headers,
    /// セクションの内容。
    SectionData,
}

/// ファイルの壊れ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    /// 先頭が `MZ` でない。
    DosMagic,
    /// `PE\0\0` が無い。
    PeMagic,
    /// オプションヘッダが形 (PE32・PE32+) の大きさに足りない、またはデータディレクトリの数が合わない。
    OptionalHeaderSize,
    /// アラインメントが 2 の冪でない、または範囲の外にある。
    Alignment,
    /// 基底が 64 KiB の倍数でない、またはイメージが番地の幅を越える。
    ImageBase,
    /// イメージの大きさが 0、上限より大きい、またはヘッダより小さい。
    ImageSize,
    /// セクションが揃っていない、イメージの外にある、順に並んでいない、または重なる。
    SectionLayout,
    /// 入口がイメージの外にある。
    EntryPoint,
    /// データディレクトリがイメージの外を指す。
    Directory,
    /// 再配置の表が壊れている、またはイメージの外を指す。
    Relocation,
    /// import の表が壊れている、またはイメージの外を指す。
    Import,
    /// 名前が終わらない、長すぎる、または表示できない文字を含む。
    Name,
    /// スレッドごとの記憶域 (TLS) のディレクトリが短い、または指すアドレスがイメージの外にある。
    Tls,
    /// export の表が壊れている、またはイメージの外を指す。
    Export,
    /// 読み込みの設定のディレクトリが短い、または SafeSEH の表がイメージの外にある。
    LoadConfig,
    /// x64 の関数の表 (例外のディレクトリ) がイメージの外にある。
    Exceptions,
    /// 資源のディレクトリが壊れている、三段でない、またはイメージの外を指す。
    Resource,
}

/// 正しいファイルだが、このローダが扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// 求めた形と違う機械。値は COFF ヘッダの `Machine`。
    Machine(u16),
    /// 求めた形と違うオプションヘッダ。値は `Magic`。
    OptionalMagic(u16),
    /// DLL を最初のイメージとして読むこと。
    Dll,
    /// DLL として読むファイルが実行ファイルである。
    NotDll,
    /// ページより小さいセクションのアラインメント。
    LowAlignment,
    /// マネージドコード (COM 記述子のディレクトリ)。
    Managed,
    /// 形に無い種類の再配置。値は種類の番号。
    RelocationType(u8),
    /// ページより大きい TLS の内容のアラインメント。値はバイト数。
    TlsAlignment(u32),
}

/// 解析の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeError {
    /// ファイルが途中で終わっている。
    Truncated(Part),
    /// ファイルが壊れている。
    Malformed(Defect),
    /// 対応範囲に無い。
    Unsupported(Feature),
}

/// import する相手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// 名前。
    Name(String),
    /// 序数。
    Ordinal(u16),
}

/// 一つの import。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// モジュールの名前 (ファイルに書かれたまま)。同じモジュールの import が一つの文字列を共有する。
    pub module: Rc<str>,
    /// 相手。
    pub symbol: Symbol,
    /// 解決したアドレスを書く場所 (イメージの先頭からの位置)。
    pub slot: u32,
}

/// スレッドごとの記憶域 (TLS) のディレクトリ (`IMAGE_TLS_DIRECTORY`)。アドレスは望む基底に
/// 置いたときの仮想アドレス (配置で基底との差を足す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tls<A = u32> {
    /// 初めの内容 (スレッドごとに写す) の始まり。
    pub start: A,
    /// 初めの内容の終わり。
    pub end: A,
    /// TLS の番号を書く場所。
    pub index: A,
    /// 呼ぶ関数のアドレスの表 (0 で終わる)。0 なら無い。
    pub callbacks: A,
    /// 初めの内容の後に 0 で埋めるバイト数。
    pub zero_fill: u32,
}

/// ヘッダの決めるスレッドのスタックの大きさ (SizeOfStackReserve・SizeOfStackCommit)。予約の 0 は既定の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackSizes<A = u32> {
    /// 予約する大きさ。
    pub reserve: A,
    /// 初めに確定する大きさ。
    pub commit: A,
}

impl StackSizes<u64> {
    /// 32 ビットの大きさ。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらない大きさなら `None` (取れる所が無い)
    /// - 後: 同じ大きさ @test(sake::guests x64call::the_default_host_matches_windows)
    #[flux_rs::spec(fn(StackSizes<u64>) -> Option<StackSizes>)]
    #[must_use]
    pub fn narrowed(self) -> Option<StackSizes> {
        Some(StackSizes { reserve: u32::try_from(self.reserve).ok()?, commit: u32::try_from(self.commit).ok()? })
    }
}

/// 実行ファイルの求める Windows の版 (MajorSubsystemVersion・MinorSubsystemVersion)。Windows はこの版で、古い
/// アプリケーションに見せる値を替える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SubsystemVersion {
    /// 上の番号。
    pub major: u16,
    /// 下の番号。
    pub minor: u16,
}

/// 配置前のイメージ。内容 (イメージの大きさ) を持つので複製しない (Clone を実装しない。
/// load::place が受け取り、その場で書き換える)。
#[derive(Debug, PartialEq, Eq)]
pub struct Image<A: Width = u32> {
    /// 望む基底。
    pub preferred_base: A,
    /// 入口 (イメージの先頭からの位置)。無いこともある。
    pub entry: Option<u32>,
    /// スレッドのスタックの大きさ。
    pub stack: StackSizes<A>,
    /// サブシステム (2 が GUI、3 がコンソール)。
    pub subsystem: u16,
    /// 求める Windows の版。
    pub subsystem_version: SubsystemVersion,
    /// 望む基底以外へ配置できるか (再配置の情報を取り除いた印 IMAGE_FILE_RELOCS_STRIPPED が無い。印も再配置の表も無いイメージは、直す
    /// 番地が無いだけで、Windows はどこへでも置く)。
    pub relocatable: bool,
    /// IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE の印があるか (Windows は印のあるイメージの再配置を、写しのもとの側で済ませる)。
    pub dynamic_base: bool,
    /// 望む基底に置いたときの内容。長さはページの倍数で、イメージの大きさに等しい。
    pub contents: Vec<u8>,
    /// ページごとの権限。`None` のページには内容を見せない。
    pub pages: Vec<Option<Prot>>,
    /// 基底との差を足す番地の場所 (イメージの先頭からの位置)。
    pub relocations: Vec<u32>,
    /// 基底との差の下の 32 ビットを足す 32 ビットの場所。番地が 32 ビットのイメージでは空。
    pub low_relocations: Vec<u32>,
    /// import。
    pub imports: Vec<Import>,
    /// スレッドごとの記憶域。
    pub tls: Option<Tls<A>>,
    /// DLL か。
    pub dll: bool,
    /// export (無ければ空)。
    pub exports: Exports,
    /// 資源のディレクトリ (.rsrc)。無ければ `None`。
    pub resources: Option<Resources>,
    /// 例外のハンドラとして呼んでよい関数 (SafeSEH)。鎖の無い x64 では使わない。
    pub handlers: Handlers,
    /// x64 の例外が関数を引く表 (.pdata)。PE32 では空。
    pub functions: Functions,
}

impl<A: Width> Image<A> {
    /// イメージの大きさ。
    ///
    /// # 契約
    /// - 後: イメージの大きさ (内容のバイト数) @test(every_guest_image_reads_the_same_as_object)
    #[must_use]
    ///
    /// 篩型で絞らない: 大きさはどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub fn size(&self) -> u32 {
        u32::try_from(self.contents.len()).unwrap_or(u32::MAX)
    }
}

/// # 契約
/// - 拒む: `at` から 2 バイトが外なら `None`
/// - 後: `at` の 16 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u16>)]
fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// 中身の `at` からの 32 ビット。
///
/// # 契約
/// - 拒む: `at` から 4 バイトが外なら `None`
/// - 後: `at` の 32 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// イメージの中の位置 (RVA) から 32 ビットを読む。
///
/// # 契約
/// - 拒む: RVA から 4 バイトがイメージの外なら `None`
/// - 後: イメージの RVA `rva` の 32 ビット
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u32>)]
fn rva_u32(contents: &[u8], rva: u32) -> Option<u32> {
    u32_at(contents, host_len(rva))
}

/// イメージの中の、0 で終わる表示可能な ASCII の名前。
///
/// # 契約
/// - 拒む: イメージの外、上限の長さまでに 0 が無い、空、または表示できない ASCII を含めば `Malformed(Name)`
/// - 後: RVA `rva` の 0 で終わる名前
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], u32) -> Result<String, PeError>)]
fn name_at(contents: &[u8], rva: u32) -> Result<String, PeError> {
    name_str_at(contents, rva).map(str::to_owned)
}

/// 名前を所有せずに PE の中から読む。
///
/// # 契約
/// - 拒む: イメージの外、上限の長さまでに 0 が無い、空、または表示できない ASCII を含めば `Malformed(Name)`
/// - 後: RVA `rva` の 0 で終わる名前
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], u32) -> Result<&str, PeError>)]
fn name_str_at(contents: &[u8], rva: u32) -> Result<&str, PeError> {
    let bad = PeError::Malformed(Defect::Name);
    let tail = contents.get(host_len(rva)..).ok_or(bad)?;
    let len = tail.iter().take(MAX_NAME.saturating_add(1)).position(|byte| *byte == 0).ok_or(bad)?;
    let text = tail.get(..len).ok_or(bad)?;
    if text.is_empty() || !text.iter().all(u8::is_ascii_graphic) {
        return Err(bad);
    }
    core::str::from_utf8(text).map_err(|_| bad)
}

/// オプションヘッダのうち、配置に使う項目。
struct Optional<A> {
    entry: u32,
    base: A,
    section_align: u32,
    size: u32,
    headers: u32,
    subsystem: u16,
    subsystem_version: SubsystemVersion,
    dll_characteristics: u16,
    stack: StackSizes<A>,
    directories: Vec<(u32, u32)>,
}

impl<A: Width> Optional<A> {
    /// ページに揃えたイメージの大きさ。
    ///
    /// # 契約
    /// - 拒む: アラインメント・大きさ・基底が置けないものなら `Malformed`、アラインメントがページより小さければ `Unsupported`
    /// - 後: ページの倍数に上げた大きさ
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 欄はどの値でも (置けなければ Err で返す)
    #[flux_rs::spec(fn(&Self) -> Result<u32, PeError>)]
    fn image_size(&self) -> Result<u32, PeError> {
        if !self.section_align.is_power_of_two() {
            return Err(PeError::Malformed(Defect::Alignment));
        }
        if self.section_align < PAGE {
            return Err(PeError::Unsupported(Feature::LowAlignment));
        }
        let size = align_up(self.size, PAGE).ok_or(PeError::Malformed(Defect::ImageSize))?;
        if size == 0 || size > MAX_IMAGE || self.headers > size || self.headers == 0 {
            return Err(PeError::Malformed(Defect::ImageSize));
        }
        if !self.base.wide().is_multiple_of(u64::from(GRANULE)) || self.base.after(size).is_none() {
            return Err(PeError::Malformed(Defect::ImageBase));
        }
        Ok(size)
    }
}

/// データディレクトリの番号。
const DIR_EXPORT: usize = 0;
const DIR_IMPORT: usize = 1;
const DIR_RESOURCE: usize = 2;
const DIR_EXCEPTION: usize = 3;
const DIR_RELOC: usize = 5;
/// IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE。
const DYNAMIC_BASE: u16 = 0x40;
const DIR_TLS: usize = 9;
const DIR_LOAD_CONFIG: usize = 10;
const DIR_COM: usize = 14;

/// # 契約
/// - 拒む: 短ければ `Truncated(OptionalHeader)`、形が `A` でなければ `Unsupported`、欄が足りないかディレクトリが 16 を超えれば `Malformed(OptionalHeaderSize)`
/// - 後: 入口、基底、セクションの粒度、大きさ、ヘッダの大きさ、サブシステムとその版、DllCharacteristics、スタックの予約と確定、データディレクトリ
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn<A>(&[u8], usize, usize) -> Result<Optional<A>, PeError>)]
fn optional<A: Width>(bytes: &[u8], at: usize, len: usize) -> Result<Optional<A>, PeError> {
    let short = PeError::Truncated(Part::OptionalHeader);
    let header = bytes.get(at..at.checked_add(len).ok_or(short)?).ok_or(short)?;
    let magic = u16_at(header, 0).ok_or(PeError::Malformed(Defect::OptionalHeaderSize))?;
    if magic != A::MAGIC {
        return Err(PeError::Unsupported(Feature::OptionalMagic(magic)));
    }
    let small = PeError::Malformed(Defect::OptionalHeaderSize);
    let field = |offset: usize| u32_at(header, offset).ok_or(small);
    // スタックとヒープの大きさの 4 つの番地の幅の欄までは、二つの形で位置が同じ。
    let sized = |index: usize| host_len(A::BYTES).checked_mul(index).and_then(|offset| offset.checked_add(72)).ok_or(small);
    let address = |offset: usize| A::read(header, offset).ok_or(small);
    let loader = sized(4)?;
    let count = host_len(field(loader.checked_add(4).ok_or(small)?)?);
    let table = loader.checked_add(8).ok_or(small)?;
    if count > 16 {
        return Err(small);
    }
    let mut directories = Vec::new();
    for index in 0..count {
        let entry = index.checked_mul(8).and_then(|offset| offset.checked_add(table)).ok_or(small)?;
        directories.push((field(entry)?, field(entry.checked_add(4).ok_or(small)?)?));
    }
    Ok(Optional {
        entry: field(16)?,
        base: address(A::BASE)?,
        section_align: field(32)?,
        size: field(56)?,
        headers: field(60)?,
        subsystem: u16_at(header, 68).ok_or(small)?,
        subsystem_version: SubsystemVersion { major: u16_at(header, 48).ok_or(small)?, minor: u16_at(header, 50).ok_or(small)? },
        dll_characteristics: u16_at(header, 70).ok_or(small)?,
        stack: StackSizes { reserve: address(sized(0)?)?, commit: address(sized(1)?)? },
        directories,
    })
}

/// セクションの特性から権限を決める。
///
/// # 契約
/// - 後: セクションの特性の読み・書き・実行のビットの権限
///
/// 篩型で絞らない: 特性はどの値でも (ビットを読むだけ)
#[flux_rs::spec(fn(u32) -> Prot)]
const fn section_prot(characteristics: u32) -> Prot {
    Prot::NONE
        .with_if(Access::Read, characteristics & 0x4000_0000 != 0)
        .with_if(Access::Write, characteristics & 0x8000_0000 != 0)
        .with_if(Access::Execute, characteristics & 0x2000_0000 != 0)
}

/// `pages` のうち、`rva` から `len` バイトにかかるページへ権限を付ける。
///
/// # 契約
/// - 拒む: 範囲があふれるかページの表の外なら `None` (途中まで付けることは無い)
/// - 後: `rva` から `len` バイトにかかるページに権限 `prot` を付ける
/// - 変える: pages
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ None で返す全関数)
#[flux_rs::spec(fn(&mut [Option<Prot>], u32, u32, Prot) -> Option<()>)]
fn mark(pages: &mut [Option<Prot>], rva: u32, len: u32, prot: Prot) -> Option<()> {
    let first = host_len(rva / PAGE);
    let end = host_len(align_up(rva.checked_add(len)?, PAGE)? / PAGE);
    for page in pages.get_mut(first..end)? {
        *page = Some(prot);
    }
    Some(())
}

/// 番地の幅が `A` の実行ファイル (DLL でない PE) を解析する。
///
/// # 契約
/// - 拒む: 読めない、壊れた、または扱わない形の PE (DLL を含む) なら、その理由
/// - 後: 置く前の実行ファイルのイメージ (内容、ページの権限、再配置、import、export、TLS) @test(every_guest_image_reads_the_same_as_object)
/// - 失敗: 何も変えない @test(a_damaged_header_still_reads_the_same_as_object)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ — 届かなければ Err で返す)
#[flux_rs::spec(fn<A>(&[u8]) -> Result<Image<A>, PeError>)]
pub fn parse<A: Width>(file: &[u8]) -> Result<Image<A>, PeError> {
    parse_image(file, false)
}

/// 番地の幅が `A` の DLL を解析する。
///
/// # 契約
/// - 拒む: 読めない、壊れた、または扱わない形の PE (DLL でないものを含む) なら、その理由
/// - 後: 置く前の DLL のイメージ @test(exports_are_read_by_name_ordinal_and_forward)
/// - 失敗: 何も変えない @test(any_damaged_library_keeps_the_runtime_whole)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ — 届かなければ Err で返す)
#[flux_rs::spec(fn<A>(&[u8]) -> Result<Image<A>, PeError>)]
pub fn parse_dll<A: Width>(file: &[u8]) -> Result<Image<A>, PeError> {
    parse_image(file, true)
}

/// PE のファイルを解析する。`dll` は DLL を求めるか。
///
/// # 契約
/// - 拒む: 読めない、壊れた、扱わない形、または `dll` と DLL の印が合わなければ、その理由
/// - 後: ヘッダとセクションを写した内容、ページの権限、ディレクトリの読み取り
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ — 届かなければ Err で返す)
#[flux_rs::spec(fn<A>(&[u8], bool) -> Result<Image<A>, PeError>)]
fn parse_image<A: Width>(file: &[u8], dll: bool) -> Result<Image<A>, PeError> {
    if file.get(..2) != Some(b"MZ") {
        return Err(if file.len() < 2 { PeError::Truncated(Part::DosHeader) } else { PeError::Malformed(Defect::DosMagic) });
    }
    let pe = host_len(u32_at(file, 0x3C).ok_or(PeError::Truncated(Part::DosHeader))?);
    let coff = pe.checked_add(4).ok_or(PeError::Truncated(Part::CoffHeader))?;
    let short = PeError::Truncated(Part::CoffHeader);
    if file.get(pe..coff).ok_or(short)? != b"PE\0\0" {
        return Err(PeError::Malformed(Defect::PeMagic));
    }
    let coff_field = |offset: usize| coff.checked_add(offset).and_then(|at| u16_at(file, at)).ok_or(short);
    let machine = coff_field(0)?;
    let section_count = usize::from(coff_field(2)?);
    let optional_len = usize::from(coff_field(16)?);
    let characteristics = coff_field(18)?;
    if machine != A::MACHINE {
        return Err(PeError::Unsupported(Feature::Machine(machine)));
    }
    let optional_at = coff.checked_add(20).ok_or(short)?;
    let opt = optional::<A>(file, optional_at, optional_len)?;
    match (characteristics & 0x2000 != 0, dll) {
        (true, false) => return Err(PeError::Unsupported(Feature::Dll)),
        (false, true) => return Err(PeError::Unsupported(Feature::NotDll)),
        (true, true) | (false, false) => {}
    }

    let size = opt.image_size()?;
    let mut contents = vec![0u8; host_len(size)];
    let mut pages = vec![None; host_len(size / PAGE)];
    let headers = file.get(..host_len(opt.headers)).ok_or(PeError::Truncated(Part::Headers))?;
    contents.get_mut(..headers.len()).ok_or(PeError::Malformed(Defect::ImageSize))?.copy_from_slice(headers);
    mark(&mut pages, 0, opt.headers, Prot::READ).ok_or(PeError::Malformed(Defect::ImageSize))?;

    // セクションはヘッダの後ろに、アドレスの順に、重ならずに並ぶ。
    let table = optional_at.checked_add(optional_len).ok_or(PeError::Truncated(Part::SectionTable))?;
    let layout = PeError::Malformed(Defect::SectionLayout);
    let mut floor = align_up(opt.headers, opt.section_align).ok_or(layout)?;
    for index in 0..section_count {
        let short = PeError::Truncated(Part::SectionTable);
        let at = index.checked_mul(40).and_then(|offset| table.checked_add(offset)).ok_or(short)?;
        let field = |offset: usize| at.checked_add(offset).and_then(|at| u32_at(file, at)).ok_or(short);
        let (virtual_size, rva, raw_size, raw_at) = (field(8)?, field(12)?, field(16)?, field(20)?);
        let prot = section_prot(field(36)?);
        let span = if virtual_size == 0 { raw_size } else { virtual_size };
        let end = rva.checked_add(span).ok_or(layout)?;
        if span == 0 || !rva.is_multiple_of(opt.section_align) || rva < floor || end > size {
            return Err(layout);
        }
        floor = align_up(end, opt.section_align).ok_or(layout)?;
        mark(&mut pages, rva, span, prot).ok_or(layout)?;
        let copied = host_len(raw_size.min(span));
        if copied != 0 {
            let short = PeError::Truncated(Part::SectionData);
            let start = host_len(raw_at);
            let source = file.get(start..start.checked_add(copied).ok_or(short)?).ok_or(short)?;
            let start = host_len(rva);
            let target = contents.get_mut(start..start.checked_add(copied).ok_or(layout)?).ok_or(layout)?;
            target.copy_from_slice(source);
        }
    }

    let entry = if opt.entry == 0 {
        None
    } else if opt.entry < size {
        Some(opt.entry)
    } else {
        return Err(PeError::Malformed(Defect::EntryPoint));
    };

    let directory = |index: usize| opt.directories.get(index).copied().filter(|(rva, len)| *rva != 0 && *len != 0);
    if directory(DIR_COM).is_some() {
        return Err(PeError::Unsupported(Feature::Managed));
    }
    let tls = directory(DIR_TLS).map(|(rva, len)| tls(&contents, opt.base, rva, len)).transpose()?;
    let Relocations { address: relocations, low: low_relocations } = match directory(DIR_RELOC) {
        Some((rva, len)) => relocations::<A>(&contents, rva, len)?,
        None => Relocations::default(),
    };
    let exports = match directory(DIR_EXPORT) {
        Some((rva, len)) => exports::exports(&contents, rva, len)?,
        None => Exports::default(),
    };
    let resources = directory(DIR_RESOURCE).map(|(rva, len)| resources::resources(&contents, rva, len)).transpose()?;
    let imports = match directory(DIR_IMPORT) {
        Some((rva, _)) => imports::<A>(&contents, rva)?,
        None => Vec::new(),
    };

    let marks = Marks { characteristics: opt.dll_characteristics, config: directory(DIR_LOAD_CONFIG), exceptions: directory(DIR_EXCEPTION) };
    let (handlers, functions) = A::exceptions(&contents, opt.base, &marks)?;
    Ok(Image {
        preferred_base: opt.base,
        entry,
        stack: opt.stack,
        subsystem: opt.subsystem,
        subsystem_version: opt.subsystem_version,
        relocatable: characteristics & 1 == 0,
        dynamic_base: opt.dll_characteristics & DYNAMIC_BASE != 0,
        handlers,
        functions,
        contents,
        pages,
        relocations,
        low_relocations,
        imports,
        tls,
        dll,
        exports,
        resources,
    })
}

/// TLS のディレクトリ (`rva` から `len` バイト)。指すアドレス (望む基底 `base` での仮想アドレス) は
/// イメージの中になければならない。内容はスレッドごとにページの境から置くので、ページまでの
/// アラインメント (Characteristics の値 13 まで) を満たす。
///
/// # 契約
/// - 拒む: 短い、欄がイメージの外、または指すアドレスがイメージの外なら `Malformed(Tls)`、ページより大きいアラインメントは `Unsupported`
/// - 後: TLS のディレクトリ (内容の始まりと終わり、番号の場所、関数の表、0 の埋め草)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn<A>(&[u8], A, u32, u32) -> Result<Tls<A>, PeError>)]
fn tls<A: Width>(contents: &[u8], base: A, rva: u32, len: u32) -> Result<Tls<A>, PeError> {
    let bad = PeError::Malformed(Defect::Tls);
    // 4 つの番地の後に、0 の埋め草の大きさと Characteristics が 4 バイトずつ続く。
    let after = A::BYTES.checked_mul(4).ok_or(bad)?;
    let align_at = after.checked_add(4).ok_or(bad)?;
    if len < align_at.checked_add(4).ok_or(bad)? {
        return Err(bad);
    }
    let field = |offset: u32| rva.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let address = |index: u32| index.checked_mul(A::BYTES).and_then(|offset| rva.checked_add(offset)).and_then(|at| A::read(contents, host_len(at))).ok_or(bad);
    let (start, end, index, callbacks, zero_fill) = (address(0)?, address(1)?, address(2)?, address(3)?, field(after)?);
    // Characteristics の 20〜23 ビット: 0 なら既定、n なら 2^(n-1) バイト。
    let align = (field(align_at)? >> 20) & 0xF;
    if align > 13 {
        return Err(PeError::Unsupported(Feature::TlsAlignment(1u32.checked_shl(align.saturating_sub(1)).unwrap_or(u32::MAX))));
    }
    let size = len64(contents.len());
    let inside = |va: A, len: u64| va.wide().checked_sub(base.wide()).and_then(|at| at.checked_add(len)).is_some_and(|end| end <= size);
    let template = end.wide().checked_sub(start.wide()).ok_or(bad)?;
    if !(inside(start, template) && inside(index, 4) && (callbacks.wide() == 0 || inside(callbacks, u64::from(A::BYTES)))) {
        return Err(bad);
    }
    Ok(Tls { start, end, index, callbacks, zero_fill })
}

/// 再配置の場所 (RVA) の、直す大きさごとの並び。
#[derive(Default)]
struct Relocations {
    /// 番地の幅の場所。
    address: Vec<u32>,
    /// 下の 32 ビットだけの場所。
    low: Vec<u32>,
}

/// # 契約
/// - 拒む: 表がイメージの外、区画の長さが違う、または場所がイメージの外なら `Malformed`、詰め物の他で形に無い種類は `Unsupported`
/// - 後: 再配置の場所 (RVA) の並び
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn<A>(&[u8], u32, u32) -> Result<Relocations, PeError>)]
fn relocations<A: Width>(contents: &[u8], rva: u32, len: u32) -> Result<Relocations, PeError> {
    let bad = PeError::Malformed(Defect::Relocation);
    let end = rva.checked_add(len).ok_or(bad)?;
    if host_len(end) > contents.len() {
        return Err(PeError::Malformed(Defect::Directory));
    }
    // 項目は 2 バイトなので、場所の数は表の長さの半分を超えない (表はイメージの中に収まる)。
    let mut places = Relocations { address: Vec::with_capacity(host_len(len / 2)), low: Vec::new() };
    let mut at = rva;
    // 8 バイトに満たない残りは、表の終わりの詰め物である。
    while end.saturating_sub(at) >= 8 {
        let page = rva_u32(contents, at).ok_or(bad)?;
        let block = rva_u32(contents, at.checked_add(4).ok_or(bad)?).ok_or(bad)?;
        let next = at.checked_add(block).ok_or(bad)?;
        if block < 8 || block % 2 != 0 || next > end {
            return Err(bad);
        }
        let mut entry = at.checked_add(8).ok_or(bad)?;
        while entry < next {
            let value = u16_at(contents, host_len(entry)).ok_or(bad)?;
            let kind = u8::try_from(value >> 12).map_err(|_| bad)?;
            // 0 は詰め物。
            if kind != 0 {
                let place = page.checked_add(u32::from(value & 0xFFF)).ok_or(bad)?;
                match A::place(kind).ok_or(PeError::Unsupported(Feature::RelocationType(kind)))? {
                    Place::Address => {
                        A::read(contents, host_len(place)).ok_or(bad)?;
                        places.address.push(place);
                    }
                    Place::Low => {
                        rva_u32(contents, place).ok_or(bad)?;
                        places.low.push(place);
                    }
                }
            }
            entry = entry.checked_add(2).ok_or(bad)?;
        }
        at = next;
    }
    Ok(places)
}

/// # 契約
/// - 拒む: 記述子・名前・表がイメージの外、片方だけ 0 の記述子、または上限を超える数なら `Malformed(Import)`
/// - 後: 記述子の順、表の順の import (モジュール、名前か序数、アドレスの表の場所)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err・None で返す全関数 — パニックしない)
#[flux_rs::spec(fn<A>(&[u8], u32) -> Result<Vec<Import>, PeError>)]
fn imports<A: Width>(contents: &[u8], rva: u32) -> Result<Vec<Import>, PeError> {
    let bad = PeError::Malformed(Defect::Import);
    let field = |at: u32, offset: u32| at.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let address = |at: u32, offset: u32| at.checked_add(offset).and_then(|at| A::read(contents, host_len(at))).map(A::wide).ok_or(bad);
    // 番地の最も上のビットが、序数の印。
    let ordinal = 1u64.rotate_right(1) >> 64u32.saturating_sub(A::BYTES.saturating_mul(8));
    let mut found = Vec::new();
    let mut descriptor = rva;
    loop {
        let (lookup, name, first) = (field(descriptor, 0)?, field(descriptor, 12)?, field(descriptor, 16)?);
        if name == 0 && first == 0 {
            return Ok(found);
        }
        if name == 0 || first == 0 {
            return Err(bad);
        }
        let module: Rc<str> = Rc::from(name_str_at(contents, name)?);
        // 名前の表が無ければ、アドレスの表が名前を兼ねる。
        let lookup = if lookup == 0 { first } else { lookup };
        let mut index = 0u32;
        loop {
            let offset = index.checked_mul(A::BYTES).ok_or(bad)?;
            let thunk = address(lookup, offset)?;
            if thunk == 0 {
                break;
            }
            let slot = first.checked_add(offset).ok_or(bad)?;
            A::read(contents, host_len(slot)).ok_or(bad)?;
            let symbol = if thunk & ordinal != 0 {
                Symbol::Ordinal(u16::try_from(thunk & 0xFFFF).map_err(|_| bad)?)
            } else {
                // 名前の前に 2 バイトのヒントがある。
                Symbol::Name(name_at(contents, u32::try_from(thunk).ok().and_then(|at| at.checked_add(2)).ok_or(bad)?)?)
            };
            if found.len() >= MAX_IMPORTS {
                return Err(bad);
            }
            found.push(Import { module: Rc::clone(&module), symbol, slot });
            index = index.checked_add(1).ok_or(bad)?;
        }
        descriptor = descriptor.checked_add(20).ok_or(bad)?;
    }
}
