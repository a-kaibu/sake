//! バッファと面とテクスチャを作ること。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 作れない形は NULL を書いて INVALIDCALL。描く先と深度の面の形式 0 は何も書かない。

use core::marker::PhantomData;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::fixed::{Deviced, device};
use super::held::Queried;
use super::image::Shape;
use super::texture::Form;
use super::words::write_words;
use crate::common::{D3D_OK, INVALIDCALL};

pub mod buffers;
pub mod surfaces;
pub mod textures;

/// 面の画素の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// CPU が Lock できる: ゲストのメモリ。
    Guest,
    /// CPU が Lock できない色の面: ホスト。
    Hosted,
    /// CPU が Lock できない深度の面。
    Depth,
}

/// 作るもの。
#[derive(Clone, Copy, Debug)]
pub enum Made {
    /// 頂点か番号のバッファ。
    Buffer(buffers::Asked),
    /// 面。
    Surface {
        /// 形。
        shape: Shape,
        /// 画素の置き方。
        storage: Storage,
    },
    /// `levels` 段のテクスチャ。
    Texture {
        /// 頼み。
        form: Form,
        /// 段の数。
        levels: u32,
    },
}

/// `owner` の装置の物を、中身の 0 の領域と一緒に作り、番地を返す頼み。
#[derive(Clone, Copy, Debug)]
pub struct NewResource {
    /// 装置。
    pub owner: u32,
    /// 作るもの。
    pub made: Made,
}

impl Ask for NewResource {
    type Reply = u32;
}

/// 作り方の頼みへの判断。
#[derive(Clone, Copy, Debug)]
pub enum Verdict {
    /// 作る。
    Make(Made),
    /// NULL を書いて INVALIDCALL。
    Refuse,
    /// 何も書かず INVALIDCALL。
    Silent,
}

/// 一つの作る関数の、引数の読み方と判断。
pub trait Requested {
    /// 引数の組。
    type Args: PortableArgs;

    /// 装置、出力先、判断。
    ///
    /// # Errors
    /// 測っていない頼み。
    fn judge<K>(state: &Queried<'_, K>, args: Self::Args) -> Result<(ComObject, Va, Verdict), Halt>;
}

/// IDirect3DDevice8 の作る関数。
pub struct Create<K, R>(PhantomData<(K, R)>);

impl<K: Deviced + 'static, R: Requested + 'static> Operation for Create<K, R> {
    type Args = R::Args;
    type State<'a> = Queried<'a, K>;
    type Ask = NewResource;
    type Next = Va;

    /// IDirect3DDevice8 の作る関数。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、測っていない頼み、書けない出力先なら止まる
    /// - 後: 作れる頼みなら作る頼み。他は判断の通りに NULL か何も書かず INVALIDCALL @test(tests::only_a_makeable_thing_is_asked_for)
    fn start(state: Queried<'_, K>, args: R::Args) -> Result<Step<NewResource, Va>, Halt> {
        let (this, out, verdict) = R::judge(&state, args)?;
        let Queried { objects, mut guest, .. } = state;
        device(objects, this)?;
        match verdict {
            Verdict::Make(made) => Ok(Step::Ask(NewResource { owner: this.0, made }, out)),
            Verdict::Refuse => {
                write_words(&mut guest, out, &[0])?;
                Ok(Step::Done(Answer::new(INVALIDCALL)))
            }
            Verdict::Silent => Ok(Step::Done(Answer::new(INVALIDCALL))),
        }
    }

    fn resume(state: Queried<'_, K>, out: Va, made: u32) -> Result<Step<NewResource, Va>, Halt> {
        let Queried { mut guest, .. } = state;
        write_words(&mut guest, out, &[made])?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}

#[cfg(test)]
mod tests;
