//! 全ての入口の [`Operation`] と、Ex の版の引数。

use core::marker::PhantomData;

use sake_winapi::args::{Color, ComObject, D3dFormat, Extent as Side, Flags, Hinstance, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::Operation;

use super::faces::invoke;
use super::types::{Ask, Data, Job, Made, Step, Surface};
use super::{Next, QUERY_INTERFACE, Texturing, begin, resumed};
use crate::calls::outside::{INVALIDCALL, Letters};
use crate::calls::texture::DEVICE9EX;
use crate::texture::Kind;
use crate::calls::{Math, Need, done};

/// Ex の版の、大きさの後から出力先の前までの引数。
type Wishes = (Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va);

/// 頼まれた大きさと、作るテクスチャの形。
#[derive(Clone, Copy)]
enum Dims {
    /// 幅と高さ。
    Flat(Side, Side),
    /// 立方体の一辺。
    Cube(Side),
    /// 幅と高さと奥行き。
    Volume(Side, Side, Side),
}

/// `ask` に大きさ `dims` と Ex の版の引数 `wishes` を入れる。
fn wished(ask: Ask, dims: Dims, (mips, usage, format, pool, filter, mip_filter, key, info, palette): Wishes) -> Ask {
    let ask = Ask { mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, filter: filter.0, mip_filter: mip_filter.0, key: key.0, info, palette, ..ask };
    match dims {
        Dims::Flat(width, height) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), ..ask },
        Dims::Cube(edge) => Ask { width: edge.0.cast_unsigned(), height: edge.0.cast_unsigned(), shape: Kind::Cube, ..ask },
        Dims::Volume(width, height, depth) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), depth: depth.0.cast_unsigned(), shape: Kind::Volume, ..ask },
    }
}

/// Ex でない版。装置が NULL でなければ、Ex の装置かを聞いてから画像を読む。
fn asking(state: &mut Math<'_>, ask: Ask) -> Next {
    let device = ask.device;
    if device == 0 {
        return done(INVALIDCALL);
    }
    let job = Job { ask, made: Made { target: 0, staging: 0, width: 0, height: 0, mips: 0, format: 0, depth: 1 }, surface: Surface::default(), upper: Surface::default(), level: 0, levels: 0, answer: 0, step: Step::Pool, face: 0, loaded: 0 };
    invoke(state, device, QUERY_INTERFACE, vec![Argument::Block(DEVICE9EX.to_vec()), Argument::Block(vec![0; 4])], job)
}

/// Ex の版: 装置が NULL なら D3DERR_INVALIDCALL。
fn extended(state: &mut Math<'_>, ask: Ask) -> Next {
    if ask.device == 0 {
        return done(INVALIDCALL);
    }
    begin::begin(state, ask)
}

macro_rules! operation {
    (impl<$($letters:ident)?> $name:ty, $args:ty, |$state:ident, $given:pat_param| $start:expr) => {
        impl<$($letters: Letters)?> Operation for $name {
            type Args = $args;
            type State<'a> = Math<'a>;
            type Ask = Need;
            type Next = Texturing;

            /// # 契約
            /// - 拒む: 装置の方法の番地、画像、名前が読めなければ access violation
            /// - 後: 装置が NULL なら D3DERR_INVALIDCALL。他は画像を読んでテクスチャを作る @test(super::tests::a_file_is_read_before_the_texture_is_made)
            fn start(mut $state: Math<'_>, $given: $args) -> Next {
                let $state = &mut $state;
                $start
            }

            /// # 契約
            /// - 後: 次の頼みか答え @test(super::tests::a_file_is_read_before_the_texture_is_made)
            fn resume(state: Math<'_>, next: Texturing, reply: Returned) -> Next {
                resumed(state, next, reply)
            }
        }
    };
}

/// D3DXCreateTextureFromFileInMemory。
pub struct TextureFromFileInMemory;

operation!(impl<> TextureFromFileInMemory, (ComObject, Va, Side, Va), |state, (device, data, size, out)| asking(state, Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out)));

/// D3DXCreateTextureFromFileInMemoryEx。
pub struct TextureFromFileInMemoryEx;

operation!(impl<> TextureFromFileInMemoryEx, (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, data, size, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateTextureFromFile{A,W}。
pub struct TextureFromFile<L>(PhantomData<L>);

operation!(impl<L> TextureFromFile<L>, (ComObject, Va, Va), |state, (device, path, out)| asking(state, Ask::plain(device.0, Data::Named(L::text(path)), out)));

/// D3DXCreateTextureFromFileEx{A,W}。
pub struct TextureFromFileEx<L>(PhantomData<L>);

operation!(impl<L> TextureFromFileEx<L>, (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, path, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Named(L::text(path)), out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateTextureFromResource{A,W}。
pub struct TextureFromResource<L>(PhantomData<L>);

operation!(impl<L> TextureFromResource<L>, (ComObject, Hinstance, Va, Va), |state, (device, module, name, out)| asking(state, Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out)));

/// D3DXCreateTextureFromResourceEx{A,W}。
pub struct TextureFromResourceEx<L>(PhantomData<L>);

operation!(impl<L> TextureFromResourceEx<L>, (ComObject, Hinstance, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, module, name, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateCubeTextureFromFileInMemory。
pub struct CubeTextureFromFileInMemory;

operation!(impl<> CubeTextureFromFileInMemory, (ComObject, Va, Side, Va), |state, (device, data, size, out)| asking(state, Ask { shape: Kind::Cube, ..Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out) }));

/// D3DXCreateCubeTextureFromFileInMemoryEx。
pub struct CubeTextureFromFileInMemoryEx;

operation!(impl<> CubeTextureFromFileInMemoryEx, (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, data, size, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateCubeTextureFromFile{A,W}。
pub struct CubeTextureFromFile<L>(PhantomData<L>);

operation!(impl<L> CubeTextureFromFile<L>, (ComObject, Va, Va), |state, (device, path, out)| asking(state, Ask { shape: Kind::Cube, ..Ask::plain(device.0, Data::Named(L::text(path)), out) }));

/// D3DXCreateCubeTextureFromFileEx{A,W}。
pub struct CubeTextureFromFileEx<L>(PhantomData<L>);

operation!(impl<L> CubeTextureFromFileEx<L>, (ComObject, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, path, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Named(L::text(path)), out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateCubeTextureFromResource{A,W}。
pub struct CubeTextureFromResource<L>(PhantomData<L>);

operation!(impl<L> CubeTextureFromResource<L>, (ComObject, Hinstance, Va, Va), |state, (device, module, name, out)| asking(state, Ask { shape: Kind::Cube, ..Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out) }));

/// D3DXCreateCubeTextureFromResourceEx{A,W}。
pub struct CubeTextureFromResourceEx<L>(PhantomData<L>);

operation!(impl<L> CubeTextureFromResourceEx<L>, (ComObject, Hinstance, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, module, name, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateVolumeTextureFromFileInMemory。
pub struct VolumeTextureFromFileInMemory;

operation!(impl<> VolumeTextureFromFileInMemory, (ComObject, Va, Side, Va), |state, (device, data, size, out)| asking(state, Ask { shape: Kind::Volume, ..Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out) }));

/// D3DXCreateVolumeTextureFromFileInMemoryEx。
pub struct VolumeTextureFromFileInMemoryEx;

operation!(impl<> VolumeTextureFromFileInMemoryEx, (ComObject, Va, Side, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, data, size, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Guest { at: data, size: size.0.cast_unsigned() }, out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateVolumeTextureFromFile{A,W}。
pub struct VolumeTextureFromFile<L>(PhantomData<L>);

operation!(impl<L> VolumeTextureFromFile<L>, (ComObject, Va, Va), |state, (device, path, out)| asking(state, Ask { shape: Kind::Volume, ..Ask::plain(device.0, Data::Named(L::text(path)), out) }));

/// D3DXCreateVolumeTextureFromFileEx{A,W}。
pub struct VolumeTextureFromFileEx<L>(PhantomData<L>);

operation!(impl<L> VolumeTextureFromFileEx<L>, (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, path, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Named(L::text(path)), out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));

/// D3DXCreateVolumeTextureFromResource{A,W}。
pub struct VolumeTextureFromResource<L>(PhantomData<L>);

operation!(impl<L> VolumeTextureFromResource<L>, (ComObject, Hinstance, Va, Va), |state, (device, module, name, out)| asking(state, Ask { shape: Kind::Volume, ..Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out) }));

/// D3DXCreateVolumeTextureFromResourceEx{A,W}。
pub struct VolumeTextureFromResourceEx<L>(PhantomData<L>);

operation!(impl<L> VolumeTextureFromResourceEx<L>, (ComObject, Hinstance, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va), |state, (device, module, name, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out)| extended(state, wished(Ask::plain(device.0, Data::Resource { module: module.0, name: L::text(name) }, out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette))));
