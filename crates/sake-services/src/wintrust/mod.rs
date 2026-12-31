//! wintrust (ファイルの署名の検証) の関数の表。処理は [`sake_crypt32_core::trust::verify`]。

use sake::win::api::{Api, api};
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::step::Blocks;
use sake_crypt32_core::trust::verify::{Loaded, Verifier, WinVerifyTrust};
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::word::Word;
use sake_winfiles::directories::Directories;

/// wintrust の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Wintrust {
    /// WTD_STATEACTION_VERIFY で渡して閉じていないハンドル (番地ごと)。
    states: BTreeSet<u32>,
}

sake::win::leaf::leaf!(Wintrust, Wintrust);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 署名を検証する関数。
static APIS: [Api; 1] = [api!(Wintrust, "WinVerifyTrust", step(verifier) WinVerifyTrust)];

/// 関数の文脈から検証の口を借りる。
fn verifier<'a>(ctx: &'a mut Ctx<'_, '_, Wintrust>) -> Box<dyn Verifier + 'a> {
    Box::new(Trust(ctx))
}

/// 関数の文脈の、検証の口。
struct Trust<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Wintrust>);

impl Verifier for Trust<'_, '_, '_> {
    fn blocks(&mut self) -> &mut dyn Blocks {
        self.0
    }

    fn names(&mut self) -> Box<dyn Directories + '_> {
        Box::new(self.0.base())
    }

    fn states(&mut self) -> &mut BTreeSet<u32> {
        &mut self.0.dll_mut().states
    }

    fn word(&self) -> Word {
        self.0.view().word()
    }

    fn now(&mut self) -> u64 {
        sake::win::kernel32::stat::file_time(&mut self.0.base())
    }

    fn loaded(&mut self, loaded: Loaded) {
        self.0.parts().1.deeds.mark(match loaded {
            Loaded::Unsigned => Deed::TrustUnsigned,
            Loaded::Signed => Deed::TrustSigned,
            Loaded::Accepted => Deed::TrustAccepted,
        });
    }
}

impl sake::win::ctx::SetsLastError for Wintrust {}
