//! 実機の画素との差 1 を、決めた画素にだけ許す比べ方 ([`sake_guestbuild::apart`]) で実機の出力と比べる。

use std::path::Path;

use sake::run::CodePage;

use super::scenario::Measured;

/// ゲスト `name` の一覧 (guest/<名前>.apart)。
pub fn listed(name: &str) -> Result<Option<String>, String> {
    sake_guestbuild::apart::listed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest"), name)
}

/// 一覧の画素の差 1 を許して比べる実機の出力。
pub struct Apart {
    /// 実機の出力。
    pub golden: &'static [u8],
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 一覧。
    pub apart: String,
}

impl Measured for Apart {
    fn measured(&self) -> (&[u8], CodePage) {
        (self.golden, self.code_page)
    }

    fn agrees(&self, got: &str, want: &str) -> bool {
        sake_guestbuild::apart::agrees(got, want, &self.apart)
    }
}
