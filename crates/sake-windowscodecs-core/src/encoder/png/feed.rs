//! 受け取った行を、絵の PNG の書き手に足す。書き手は最初の行で作る。

use sake_image::png_write::{Header, Writer};
use sake_winapi::step::Halt;

use crate::cases::WindowscodecsCase;
use crate::encoder::{Coder, Draft};
use crate::encoder::asking::mismatched;

use super::Kind;

/// PNG の PLTE に入る色の数。
const COLORS: usize = 256;

/// `draft` の形式 `kind` の PNG に、WIC の並びの行 `rows` を足し、書き出せるようになったファイルのバイトを返す。
///
/// # 契約
/// - 拒む: 257 色からのパレットは `UnmeasuredEncoder` で止まる
/// - 後: 返すのは [`Writer::rows`] の答え @test(sake::guests wicencpng::the_default_host_matches_windows)
/// - 失敗: 何も変えないのは止まるときだけ
pub(in crate::encoder) fn fed(draft: &mut Draft, kind: Kind, mut rows: Vec<u8>) -> Result<Vec<u8>, Halt> {
    kind.store(&mut rows);
    if draft.writer.is_none() {
        let size = draft.size.ok_or_else(mismatched)?;
        if draft.colors.len() > COLORS {
            return Err(Halt::Refused(WindowscodecsCase::UnmeasuredEncoder.into()));
        }
        let colors = kind.palette(&draft.colors);
        let header = Header { width: size.width, height: size.height, sample: kind.sample(), per_metre: draft.density, colors: &colors, filtering: draft.settings.filter, scan: draft.settings.scan };
        draft.writer = Some(Coder::Png(Box::new(Writer::new(&header).ok_or_else(mismatched)?)));
    }
    let Some(Coder::Png(writer)) = &mut draft.writer else { return Err(mismatched()) };
    match writer.rows(&rows) {
        Some(bytes) => Ok(bytes),
        None => Err(mismatched()),
    }
}
