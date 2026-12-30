//! 私有のデータの方法。

use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt};

use super::{D3d8Case, Described, Resourcing, object, object_mut, read_words, refused};
use crate::common::{D3D_OK, NOTFOUND, OUTOFMEMORY, PRIVATE_LIMIT, Unsized, sized};

/// 測った私有のデータの旗 (値の写し)。
const BY_VALUE: u32 = 0;

/// IDirect3DResource8::SetPrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでない、インターフェイスを持たせる旗、読めない引数なら止まる
/// - 後: 番号の値を写して D3D_OK。大きさ 0 は空の値にして E_OUTOFMEMORY @test(sake_d3d9_core::d3d8::resource::tests::private_data_comes_back)
pub fn set_private_data<K: Described>(state: Resourcing<'_, K>, (this, key, data, size, flags): (ComObject, Va, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let held = object_mut(objects, this.0)?;
    if flags.0 != BY_VALUE || size.0 > PRIVATE_LIMIT {
        return Err(refused(D3d8Case::PrivateObject));
    }
    let key = read_words(&mut guest, key)?;
    let mut bytes = vec![0; usize::try_from(size.0).map_err(|_| Halt::Broken(Broken::State("私有のデータの大きさ")))?];
    guest.read_into(data, &mut bytes).map_err(|_| refused(D3d8Case::UnreadableArgs))?;
    held.private.insert(key, bytes);
    Ok(Answer::new(if size.0 == 0 { OUTOFMEMORY } else { D3D_OK }))
}

/// IDirect3DResource8::GetPrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない引数、書けない出力先なら止まる
/// - 後: 値と大きさを書いて D3D_OK。`data` が NULL なら大きさだけを書いて D3D_OK、足りない大きさなら要る大きさを書いて D3DERR_MOREDATA、無い番号は何も書かず D3DERR_NOTFOUND @test(sake_d3d9_core::d3d8::resource::tests::private_data_comes_back)
pub fn get_private_data<K: Described>(state: Resourcing<'_, K>, (this, key, data, size): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let key = read_words(&mut guest, key)?;
    let Some(bytes) = object(objects, this.0)?.private.get(&key) else {
        return Ok(Answer::new(NOTFOUND));
    };
    let len = u32::try_from(bytes.len()).map_err(|_| Halt::Broken(Broken::State("私有のデータの大きさ")))?;
    let early = sized(&mut guest, (data, size), len).map_err(|side| {
        refused(match side {
            Unsized::Unreadable => D3d8Case::UnreadableArgs,
            Unsized::Unwritable => D3d8Case::UnwritableOut,
        })
    })?;
    if let Some(answer) = early {
        return Ok(Answer::new(answer));
    }
    guest.write(data, bytes).map_err(|_| refused(D3d8Case::UnwritableOut))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DResource8::FreePrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでないか、読めない引数なら止まる
/// - 後: 番号の値を消して D3D_OK。無い番号は D3DERR_NOTFOUND @test(sake_d3d9_core::d3d8::resource::tests::private_data_comes_back)
pub fn free_private_data<K: Described>(state: Resourcing<'_, K>, (this, key): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let key = read_words(&mut guest, key)?;
    let found = object_mut(objects, this.0)?.private.remove(&key).is_some();
    Ok(Answer::new(if found { D3D_OK } else { NOTFOUND }))
}
