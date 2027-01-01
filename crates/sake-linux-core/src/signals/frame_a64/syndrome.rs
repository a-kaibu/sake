//! 失敗のときにカーネルが覚える番地と症候 (ESR)。後で配るシグナルの枠にも同じ値が載る。

/// データの失敗の症候の基本の値 (EL0 からの data abort、32 ビットの命令)。
const DATA_ABORT: u64 = 0x9200_0000;
/// 命令の読み出しの失敗の症候の基本の値。
const INSTRUCTION_ABORT: u64 = 0x8200_0000;
/// 書き込みで失敗したことを示すビット (WnR)。
const WRITING: u64 = 0x40;
/// 利用者の番地の空間の末尾の次。
const USER_END: u64 = 1 << 48;

/// ページ表の、変換できなくなる段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// ページはあるが、触り方が許されない (権限の失敗、3 段目)。
    Refused,
    /// 512 GiB の範囲に何も無い。
    Zero,
    /// 1 GiB の範囲に何も無い。
    One,
    /// 2 MiB の範囲に何も無い。
    Two,
    /// ページだけが無い。
    Three,
}

impl Level {
    /// 失敗の状態の欄 (FSC)。
    const fn status(self) -> u64 {
        match self {
            Level::Refused => 0x0F,
            Level::Zero => 0x04,
            Level::One => 0x05,
            Level::Two => 0x06,
            Level::Three => 0x07,
        }
    }
}

/// 失敗した触れ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
    /// 命令の読み出し。
    Fetch,
}

/// 最後の失敗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fault {
    /// sigcontext の fault_address。
    pub address: u64,
    /// 症候。失敗していないか、症候を残さない失敗なら `None`。
    pub syndrome: Option<u64>,
}

/// 番地 `address` のページを、`level` の段で触れなかった失敗。
///
/// # 契約
/// - 後: 利用者の空間の外の番地は、段と書き込みを隠した値 @test(a_page_fault_names_its_level)
#[must_use]
pub const fn page(address: u64, level: Level, touch: Touch) -> Fault {
    let (base, writing) = match touch {
        Touch::Read => (DATA_ABORT, 0),
        Touch::Write => (DATA_ABORT, WRITING),
        Touch::Fetch => (INSTRUCTION_ABORT, 0),
    };
    // (カーネルの番地の失敗は、一律に 0 段目の変換の失敗にする)
    let syndrome = if address >= USER_END { base | Level::Zero.status() } else { base | writing | level.status() };
    Fault { address, syndrome: Some(syndrome) }
}

/// 大きさの倍数でない番地 `address` への、原子的な読み書きの失敗。
///
/// # 契約
/// - 後: 番地と、境の揃っていない data abort の症候 @test(alignment_faults_match_linux)
#[must_use]
pub const fn data_alignment(address: u64, write: bool) -> Fault {
    let writing = if write { WRITING } else { 0 };
    Fault { address, syndrome: Some(DATA_ABORT | 0x21 | writing) }
}

/// 16 の倍数でない SP を番地に使った失敗。
///
/// # 契約
/// - 後: 番地は 0 @test(alignment_faults_match_linux)
#[must_use]
pub const fn sp_alignment() -> Fault {
    Fault { address: 0, syndrome: Some(0x9A00_0000) }
}

/// 4 の倍数でない PC の失敗。
///
/// # 契約
/// - 後: 番地は 0 @test(alignment_faults_match_linux)
#[must_use]
pub const fn pc_alignment() -> Fault {
    Fault { address: 0, syndrome: Some(0x8A00_0000) }
}
