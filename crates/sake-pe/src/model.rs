//! 読んだ実行ファイルの形。

use super::*;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
    #[must_use]
    pub fn narrowed(self) -> Option<StackSizes> {
        Some(StackSizes { reserve: u32::try_from(self.reserve).ok()?, commit: u32::try_from(self.commit).ok()? })
    }
}

/// 実行ファイルの求める Windows の版 (MajorSubsystemVersion・MinorSubsystemVersion)。Windows はこの版で、古い
/// アプリケーションに見せる値を替える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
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
    pub fn size(&self) -> u32 {
        u32::clamped(self.contents.len())
    }
}
