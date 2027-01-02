//! データとして読み込んだモジュール (LOAD_LIBRARY_AS_DATAFILE) のハンドル: ファイルを置いた基底に、下の位の印 1 を足す
//! (Windows 実機 guest/datafile.golden の low)。

use sake_core::end::Broken;
use sake_geom::Span;
use sake_winapi::args::Handle;
use sake_winapi::step::Halt;

use crate::mapping::{Sections, calls};
use crate::sync::SectionKey;

/// 中身を入れた写像 (ハンドル `mapping`、鍵 `key`) の `len` バイトの見え方を置き、写像のハンドルを閉じる。答えは見え方の基底で、置けなければ `None`。
///
/// # Errors
/// 見え方の置き方の失敗、登録の無い写像。
pub fn place(space: &mut dyn Sections, (mapping, key): (Handle, SectionKey), len: u32) -> Result<Option<u32>, Halt> {
    let Ok(base) = calls::read_view(space, mapping, Span { start: 0, len })? else { return Ok(None) };
    space.handles().remove(mapping).ok_or(Halt::Broken(Broken::State("作った写像のハンドルが無い")))?;
    calls::close(space, key)?;
    Ok(Some(base))
}

/// データファイルの印。
const MARK: u32 = 1;
/// ハンドルの下の位で印に使う部分。
const MARKS: u32 = 3;

/// 基底 `base` に置いたデータファイルのハンドル。
///
/// # 契約
/// - 前: `base` は 64 KiB の倍数 @caller
/// - 後: `base` に印を足した値 @test(a_handle_names_its_base)
#[must_use]
pub const fn handle(base: u32) -> u32 {
    base | MARK
}

/// ハンドル `module` がデータファイルのものなら、置いた基底。
///
/// # 契約
/// - 後: 下の 2 ビットが印なら残りの位、他は `None` @test(a_handle_names_its_base)
#[must_use]
pub const fn base(module: u32) -> Option<u32> {
    if module & MARKS == MARK { Some(module & !MARKS) } else { None }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_handle_names_its_base() {
        assert_eq!(super::base(super::handle(0x0123_0000)), Some(0x0123_0000));
        assert_eq!(super::base(0x0123_0000), None);
        assert_eq!(super::base(0x0123_0002), None);
    }
}
