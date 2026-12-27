//! 呼んだプログラムの幅の WNDCLASS・WNDCLASSEX を、32 ビットの欄の語にする ([`super`])。

use sake::end::{End, Unsupported};
use sake::win::ctx::Ctx;
use sake::win::portable::WndClassIn;
use sake::win::{Reply, state};

use crate::User;

/// `wc` の構造体 `name` を読み、32 ビットの並びの先頭 `N` 語にする。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事。32 ビットに収まらない欄なら、関数 `api` を名前を付けて `End`
/// - 後: 欄の語 @test(sake::guests classexa::the_default_host_matches_windows) @test(sake::guests x64user::the_default_host_matches_windows)
pub(super) fn fields<const N: usize>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, wc: WndClassIn, name: &str) -> Result<Result<[u32; N], Reply>, End> {
    let size = wc.size(name).ok_or(state("クラスの構造体が型の表に無い"))?;
    let bytes = match ctx.read_vec_or_raise(wc.at(), size)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let narrow = wc.narrowed(name, bytes).map_err(|lost| End::Unsupported(Unsupported::Wide { api, lost }))?;
    let mut words = [0; N];
    for (word, chunk) in words.iter_mut().zip(narrow.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(Ok(words))
}
