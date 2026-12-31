//! 版ごとのインターフェイスを、参照を一つ増やして渡す関数。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::face::Face;
use super::{Make, NewFace};
use crate::borrow::Surfaces;
use crate::codes::DD_OK;

mod attached;
pub mod handlers;
pub mod interfaces;
pub mod query;

/// 渡すインターフェイスと出力先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lent {
    /// 渡すインターフェイス。
    pub face: Face,
    /// 番地を書く所。
    pub out: Va,
    /// 渡せたと書く所 (GetBackgroundDepth2)。
    pub valid: Option<Va>,
}

/// 区画を作る前の手の結果。
#[derive(Debug)]
pub enum Found {
    /// 渡さずに、この値を返す。
    Done(u32),
    /// このインターフェイスを渡して DD_OK。
    Lend(Lent),
}

/// 版ごとのインターフェイスを渡す関数の、何を渡すかを決める手。
pub trait Lending {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめ、渡すインターフェイスを決める。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn find(state: &mut Surfaces<'_>, args: Self::Args) -> Result<Found, Halt>;
}

/// [`Lending`] を [`Operation`] にする。
pub struct LendFace<T>(PhantomData<T>);

/// 番地 `at` の参照を増やして書き、DD_OK。
fn lend(mut state: Surfaces<'_>, Lent { face: _, out, valid }: Lent, at: u32, answer: Answer) -> Result<Step<Make, Lent>, Halt> {
    state.lend(out, ComObject(at))?;
    if let Some(valid) = valid {
        state.put_words(valid, &[1])?;
    }
    Ok(Step::Done(answer))
}

impl<T: Lending> Operation for LendFace<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Make;
    type Next = Lent;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Make, Lent>, Halt> {
        let mut state = state;
        let lent = match T::find(&mut state, args)? {
            Found::Done(value) => return Ok(Step::Done(Answer::new(value))),
            Found::Lend(lent) => lent,
        };
        match state.table.known_face(lent.face)? {
            Some(at) => lend(state, lent, at, Answer::new(DD_OK)),
            None => Ok(Step::Ask(Make(NewFace::Of(lent.face)), lent)),
        }
    }

    fn resume(state: Surfaces<'_>, lent: Lent, at: u32) -> Result<Step<Make, Lent>, Halt> {
        state.table.add_face(lent.face, at)?;
        // 実機: IDirect3D を作ると最後のエラーは 0 になる (guest/ddshare.golden)。
        let answer = if matches!(lent.face, Face::Direct3d { .. }) { Answer::fail(WinError::SUCCESS, DD_OK) } else { Answer::new(DD_OK) };
        lend(state, lent, at, answer)
    }
}
