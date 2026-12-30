//! 画像でない出所の入口と、全ての入口の [`Operation`]。

use core::marker::PhantomData;

use sake_winapi::args::{Capacity, Color, ComObject, D3dFormat, DataLength, Flags, Hinstance};
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Operation, Step};

use super::picture::{Wish, from_memory};
use super::{After, Job, Loading, Math, Need, Next, Request, Rows, Source, copy, resumed, surface};
use crate::calls::outside::{INVALIDCALL, Letters};
use crate::calls::read_words;

/// D3DXLoadSurfaceFromMemory。
pub struct LoadFromMemory;

/// D3DXLoadSurfaceFromFileInMemory。
pub struct LoadFromFileInMemory;

/// D3DXLoadSurfaceFromSurface。
pub struct LoadFromSurface;

/// D3DXLoadSurfaceFromFile{A,W}。
pub struct LoadFromFile<L>(PhantomData<L>);

/// D3DXLoadSurfaceFromResource{A,W}。
pub struct LoadFromResource<L>(PhantomData<L>);

macro_rules! operation {
    ($(#[$doc:meta])* impl<$($letters:ident)?> $name:ty, $args:ty, |$state:ident, $given:pat_param| $start:expr) => {
        impl<$($letters: Letters)?> Operation for $name {
            type Args = $args;
            type State<'a> = Math<'a>;
            type Ask = Need;
            type Next = Loading;

            $(#[$doc])*
            fn start($state: Math<'_>, $given: $args) -> Next {
                $start
            }

            /// # 契約
            /// - 後: 次の頼みか答え @test(tests::the_surface_is_locked_written_and_released)
            fn resume(state: Math<'_>, next: Loading, reply: Returned) -> Next {
                resumed(state, next, reply)
            }
        }
    };
}

operation!(
    /// # 契約
    /// - 拒む: 読む矩形か面の方法の番地が読めなければ access violation
    /// - 後: 面か画素か読む矩形が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は面の GetDesc を呼ぶ @test(tests::the_surface_is_locked_written_and_released)
    impl<> LoadFromMemory,
    (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color),
    |state, (surface, _, to, memory, format, pitch, _, from, filter, key)| {
        if surface.0 == 0 || memory.get() == 0 || from.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let mut state = state;
        let from = read_words(&mut state.guest, from)?;
        let request = Request { surface: surface.0, to, from, filter: filter.0, key: key.0 };
        let source = Source::Memory(Rows { at: memory, format: format.0, pitch: pitch.0 });
        surface::begin(state, Job { request, source, after: After::Answer })
    }
);

operation!(
    /// # 契約
    /// - 拒む: 読めないデータと矩形、書けない情報の出力先は access violation、扱わない画像なら止める
    /// - 後: 画像を確かめてから面を呼ぶ @test(tests::a_picture_is_checked_before_the_surface)
    impl<> LoadFromFileInMemory,
    (ComObject, Va, Va, Va, Capacity, Va, Flags, Color, Va),
    |state, (surface, _, to, data, size, from, filter, key, info)| {
        let wish = Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info };
        from_memory(state, wish, data, size.get())
    }
);

operation!(
    /// # 契約
    /// - 拒む: 矩形か面の方法の番地が読めなければ access violation
    /// - 後: どちらかの面が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は書く面の GetDesc を呼ぶ @test(tests::surfaces_in_the_default_pool_are_stretched)
    impl<> LoadFromSurface,
    (ComObject, Va, Va, ComObject, Va, Va, Flags, Color),
    |state, (target, _, to, source, _, from, filter, key)| {
        if target.0 == 0 || source.0 == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        copy::begin(state, copy::Call { target: target.0, to, source: source.0, from, filter: filter.0, key: key.0 })
    }
);

operation!(
    /// # 契約
    /// - 後: 名前が NULL なら D3DERR_INVALIDCALL、他はファイル全体の読み込みを頼む @test(tests::a_picture_is_checked_before_the_surface)
    impl<L> LoadFromFile<L>,
    (ComObject, Va, Va, Va, Va, Flags, Color, Va),
    |_state, (surface, _, to, path, from, filter, key, info)| {
        if path.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let wish = Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info };
        Ok(Step::Ask(Need::Read(L::text(path)), Loading::File(wish)))
    }
);

operation!(
    /// # 契約
    /// - 後: 資源を引くことを頼む。面は引いた後で見る @test(tests::a_picture_is_checked_before_the_surface)
    impl<L> LoadFromResource<L>,
    (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va),
    |_state, (surface, _, to, module, name, from, filter, key, info)| {
        let wish = Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info };
        Ok(Step::Ask(Need::Resource { module: module.0, name: L::text(name) }, Loading::Resource(wish)))
    }
);
