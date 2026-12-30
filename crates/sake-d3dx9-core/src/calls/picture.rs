//! D3DXGetImageInfoFromFile{InMemory,A,W} と D3DXGetImageInfoFromResource{A,W}。見出しの読み方は [`crate::image`] にある
//! (guest/d3dximage.golden、guest/d3dxtexres.golden)。

use core::marker::PhantomData;

use sake_num::host_len;
use sake_winapi::args::{Capacity, Hinstance};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Need;
use super::outside::{INVALIDCALL, INVALIDDATA, Letters, found, opened};
use crate::image as rules;

#[cfg(test)]
mod tests;

/// D3D_OK。
const OK: u32 = 0;

/// 読んだ中身の答え。出力先 `info` が NULL なら中身を見ずに成功する。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 空は D3DERR_INVALIDCALL、読めない中身は D3DXERR_INVALIDDATA で出力先はそのまま、他は D3DXIMAGE_INFO を書いて D3D_OK @test(tests::the_information_is_written_only_for_a_readable_picture)
fn answer(guest: &mut Guest<'_>, data: &[u8], info: Va) -> Result<Answer, Halt> {
    if data.is_empty() {
        return Ok(Answer::new(INVALIDCALL));
    }
    if info.get() == 0 {
        return Ok(Answer::new(OK));
    }
    let Some(found) = rules::info(data) else { return Ok(Answer::new(INVALIDDATA)) };
    guest.write_words(info, &found.words())?;
    Ok(Answer::new(OK))
}

/// D3DXGetImageInfoFromFileInMemory。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: データが NULL か大きさ 0 は D3DERR_INVALIDCALL、出力先が NULL なら読まずに D3D_OK、他は読んだ中身の答え @test(tests::the_information_is_written_only_for_a_readable_picture)
pub fn image_info_in_memory(mut guest: Guest<'_>, (data, size, info): (Va, Capacity, Va)) -> Result<Answer, Halt> {
    if data.get() == 0 || size.get() == 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    if info.get() == 0 {
        return Ok(Answer::new(OK));
    }
    let bytes = guest.read_vec(data, host_len(size.get()))?;
    answer(&mut guest, &bytes, info)
}

/// D3DXGetImageInfoFromFile{A,W}。続きは情報を書く番地。
pub struct FileInfo<L>(PhantomData<L>);

impl<L: Letters> Operation for FileInfo<L> {
    type Args = (Va, Va);
    type State<'a> = Guest<'a>;
    type Ask = Need;
    type Next = Va;

    /// # 契約
    /// - 後: 名前が NULL なら D3DERR_INVALIDCALL、他はファイル全体の読み込みを頼む @test(tests::a_file_is_asked_for_and_answered)
    fn start(_: Guest<'_>, (path, info): (Va, Va)) -> Result<Step<Need, Va>, Halt> {
        if path.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        Ok(Step::Ask(Need::Read(L::text(path)), info))
    }

    /// # 契約
    /// - 拒む: 出力先に書けなければ access violation
    /// - 後: 読めなければ理由の答え、読めたら中身の答え @test(tests::a_file_is_asked_for_and_answered)
    fn resume(mut guest: Guest<'_>, info: Va, reply: Returned) -> Result<Step<Need, Va>, Halt> {
        match opened(reply)? {
            Ok(bytes) => answer(&mut guest, &bytes, info).map(Step::Done),
            Err(failed) => Ok(Step::Done(failed)),
        }
    }
}

/// D3DXGetImageInfoFromResource{A,W}。続きは情報を書く番地。
pub struct ResourceInfo<L>(PhantomData<L>);

impl<L: Letters> Operation for ResourceInfo<L> {
    type Args = (Hinstance, Va, Va);
    type State<'a> = Guest<'a>;
    type Ask = Need;
    type Next = Va;

    /// # 契約
    /// - 後: 資源を引くことを頼む @test(tests::a_resource_is_looked_up_and_read)
    fn start(_: Guest<'_>, (module, name, info): (Hinstance, Va, Va)) -> Result<Step<Need, Va>, Halt> {
        Ok(Step::Ask(Need::Resource { module: module.0, name: L::text(name) }, info))
    }

    /// # 契約
    /// - 拒む: 読めない中身の番地と書けない出力先は access violation
    /// - 後: 資源が無ければ D3DXERR_INVALIDDATA (最後のエラーは引いた側のもの)、在れば中身の答え @test(tests::a_resource_is_looked_up_and_read)
    fn resume(mut guest: Guest<'_>, info: Va, reply: Returned) -> Result<Step<Need, Va>, Halt> {
        let Some((data, size)) = found(&reply)? else { return Ok(Step::Done(Answer::new(INVALIDDATA))) };
        let bytes = guest.read_vec(data, host_len(size))?;
        answer(&mut guest, &bytes, info).map(Step::Done)
    }
}
