//! wintrust (ファイルの署名の検証) の関数。判定は [`sake_crypt32_core::authenticode::judge`]。

use sake::win::ctx::DllState as _;
use sake::win::leaf::enter;
use sake_save::Save;

pub mod cases;
mod verify;

/// 渡して閉じていない状態のハンドル (番地ごと)。
#[derive(Debug, Default, Save)]
pub struct Wintrust {
    /// ファイルを読むのを待つ WinVerifyTrust。
    #[save(1, absent = sake_ordered::BTreeMap::new())]
    reads: sake_ordered::BTreeMap<kome::IoId, verify::Waiting>,
    /// WTD_STATEACTION_VERIFY で渡して閉じていないハンドル (番地ごとに 1)。
    #[save(2, absent = sake_ordered::BTreeMap::new())]
    states: sake_ordered::BTreeMap<u32, u8>,
}

sake::win::leaf::leaf!(Wintrust, Wintrust, reads READS);

/// ファイルの読み込みの続き。
const READS: sake::win::leaf::Reads = sake::win::leaf::Reads {
    settled: |loans, process, at, finished| verify::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        let (wintrust, _, _) = Wintrust::lend(loans, win.process()).ok_or(sake::win::state("wintrust の状態"))?;
        wintrust.reads.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&verify::APIS];

impl sake::win::ctx::SetsLastError for Wintrust {}
