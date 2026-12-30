//! 画像から読む版の、面を呼ぶ前の確かめ。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Step};

use super::pixels::loaded;
use super::{After, Job, Math, Next, Request, Source, surface};
use crate::calls::outside::{INVALIDCALL, INVALIDDATA, found, opened};
use crate::calls::read_words;

/// 画像から読む版の、画像の置き場の他の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wish {
    /// 書く面。
    pub(super) surface: u32,
    /// 書く矩形の番地。
    pub(super) to: Va,
    /// 読む矩形の番地 (NULL は画像の全体)。
    pub(super) from: Va,
    /// フィルタ。
    pub(super) filter: u32,
    /// 色抜きの色。
    pub(super) key: u32,
    /// D3DXIMAGE_INFO を書く番地 (NULL は書かない)。
    pub(super) info: Va,
}

/// ゲストのメモリの画像から読む。
///
/// # 契約
/// - 拒む: 読めないデータは access violation、他は [`checked`]
/// - 後: 面かデータが NULL か大きさ 0 は D3DERR_INVALIDCALL、他は [`checked`] @test(tests::a_picture_is_checked_before_the_surface)
pub(super) fn from_memory(mut state: Math<'_>, wish: Wish, data: Va, size: u32) -> Next {
    if wish.surface == 0 || data.get() == 0 || size == 0 {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    let bytes = state.guest.read_vec(data, host_len(size))?;
    checked(state, wish, &bytes, Source::Picture { at: data, size })
}

/// ファイルを読む頼みの答え。
pub(super) fn file_read(state: Math<'_>, wish: Wish, reply: Returned) -> Next {
    let bytes = match opened(reply)? {
        Ok(bytes) => bytes,
        Err(failed) => return Ok(Step::Done(failed)),
    };
    if wish.surface == 0 || bytes.is_empty() {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    let source = Source::File(bytes.clone());
    checked(state, wish, &bytes, source)
}

/// 資源を引く頼みの答え。
pub(super) fn resource_found(state: Math<'_>, wish: Wish, reply: &Returned) -> Next {
    let Some((data, size)) = found(reply)? else { return Ok(Step::Done(Answer::new(INVALIDDATA))) };
    from_memory(state, wish, data, size)
}

/// 画像 `bytes` を確かめて情報を書き、読む矩形を確かめて面を呼ぶ。
///
/// # 契約
/// - 拒む: 読めない矩形と書けない情報の出力先は access violation、扱わない画像なら止める
/// - 後: 読めない画像は D3DXERR_INVALIDDATA。他は情報を書き、矩形が画像の外なら D3DERR_INVALIDCALL、そうでなければ面を呼ぶ @test(tests::a_picture_is_checked_before_the_surface)
fn checked(mut state: Math<'_>, wish: Wish, bytes: &[u8], source: Source) -> Next {
    let info = match loaded(bytes)? {
        Ok((info, _)) => info,
        Err(answer) => return Ok(Step::Done(Answer::new(answer))),
    };
    if wish.info.get() != 0 {
        state.guest.write_words(wish.info, &info.words())?;
    }
    let from = if wish.from.get() == 0 { [0, 0, info.width, info.height] } else { read_words(&mut state.guest, wish.from)? };
    let [left, top, right, bottom] = from;
    if left > right || top > bottom || right > info.width || bottom > info.height {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    let request = Request { surface: wish.surface, to: wish.to, from, filter: wish.filter, key: wish.key };
    surface::begin(state, Job { request, source, after: After::Answer })
}
