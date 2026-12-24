//! Windows の実機でだけ動かす実行ファイル (guest/native) が、どの機械でも作れること。
//!
//! 動かすのは CI の Windows だけなので、宣言した関数が結合するライブラリ (guest/*.def) に無い誤りは、そこで動かすまで見えない。

use std::path::Path;

use sake_guestbuild::guests::{helper, libraries};
use sake_harness::Scratch;

#[test]
fn every_native_helper_links() -> Result<(), Box<dyn std::error::Error>> {
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest");
    let scratch = Scratch::new("native helpers")?;
    let libs = libraries(&guest, scratch.path())?;
    for file in std::fs::read_dir(guest.join("native"))? {
        let path = file?.path();
        let name = path.file_stem().and_then(|name| name.to_str()).ok_or("名前が UTF-8 でない")?;
        helper(&guest, scratch.path(), &libs, name)?;
    }
    Ok(())
}
