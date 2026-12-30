//! D3DXCheckVersion と、装置のプロファイルの名前の関数。名前を決める規則は [`crate::profile`] にある。
//!
//! 名前は装置の GetDeviceCaps の答えで決まる。装置はゲストの書いたオブジェクトかもしれないので、Windows と同じく仮想関数の表の
//! GetDeviceCaps を呼ぶ。名前の文字列は、初めて求められたときに全部をプロセスのヒープの一つのブロックに置く。

use sake_core::end::Broken;
use sake_num::len32;
use sake_save::Save;
use sake_winapi::args::{ComObject, Revision};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Need;
use crate::address::Stride;
use crate::profile::{self as rules, CAPS_WORDS, Kind, Profile, Versions};

#[cfg(test)]
mod tests;

/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = CAPS_WORDS * 4;
/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// 名前一つの置き場のバイト数 (6 文字と 0 と詰め物)。
const NAME_STRIDE: u32 = 8;

/// D3DXCheckVersion。
///
/// # 契約
/// - 後: 版がこの DLL の版なら TRUE、違えば FALSE @test(tests::only_this_version_is_accepted)
pub fn check_version(_: Guest<'_>, (d3d, d3dx): (Revision, Revision)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(rules::sdk_matches(Versions { d3d: d3d.0, d3dx: d3dx.0 }))))
}

/// プロファイルの名前の関数の借りる状態。
pub struct Naming<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 名前の置き場の番地。置くまで 0。
    pub names: &'a mut u32,
}

/// プロファイルの名前の関数の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Named {
    /// GetDeviceCaps を呼んだ。
    Caps {
        /// 頂点シェーダーの名前を求めている。
        vertex: bool,
    },
    /// 名前の置き場のブロックを取る。
    Names(Profile),
}

/// 名前 `name` の、置き場 `base` の中の番地を返す答え。
fn address(base: u32, name: Profile) -> Result<Answer, Halt> {
    let number = Profile::ALL.iter().position(|known| *known == name).and_then(len32);
    number.and_then(|number| Stride { base, step: NAME_STRIDE }.checked(number)).map(Answer::new).ok_or(Halt::Broken(Broken::State("プロファイルの名前の番地")))
}

/// 装置 `device` の GetDeviceCaps を頼む。
fn ask(state: &mut Naming<'_>, device: ComObject, vertex: bool) -> Result<Step<Need, Named>, Halt> {
    if device.0 == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let [table] = state.guest.words(Va::new(device.0))?;
    let [target] = state.guest.words(Va::new(Stride { base: table, step: 4 }.at(GET_DEVICE_CAPS)))?;
    let args = vec![Argument::Value(device.0), Argument::Block(vec![0; CAPS_BYTES])];
    Ok(Step::Ask(Need::Call(Invoke { target, args }), Named::Caps { vertex }))
}

/// GetDeviceCaps か名前の置き場の答えから続ける。
fn answered(state: Naming<'_>, next: Named, reply: Returned) -> Result<Step<Need, Named>, Halt> {
    let mut guest = state.guest;
    match next {
        Named::Caps { vertex } => {
            if reply.value.cast_signed() < 0 {
                return Ok(Step::Done(Answer::new(0)));
            }
            let caps = reply.blocks.last().and_then(|block| <&[u8; CAPS_BYTES]>::try_from(block.as_slice()).ok()).ok_or(Halt::Broken(Broken::State("装置に渡した D3DCAPS9 が戻っていない")))?;
            let mut words = [0; CAPS_WORDS];
            for (to, from) in words.iter_mut().zip(caps.as_chunks::<4>().0) {
                *to = u32::from_le_bytes(*from);
            }
            let Some(name) = rules::profile(&words, if vertex { Kind::Vertex } else { Kind::Pixel }) else { return Ok(Step::Done(Answer::new(0))) };
            if *state.names != 0 {
                return address(*state.names, name).map(Step::Done);
            }
            let size = len32(Profile::ALL.len()).and_then(|count| Stride { base: 0, step: NAME_STRIDE }.checked(count));
            let size = size.ok_or(Halt::Broken(Broken::State("プロファイルの名前の置き場の大きさ")))?;
            Ok(Step::Ask(Need::Take(size), Named::Names(name)))
        }
        Named::Names(name) => {
            if reply.value == 0 {
                return Err(Halt::Exhausted(kome::Resource::BackingBytes));
            }
            let mut bytes = Vec::new();
            for known in Profile::ALL {
                bytes.extend_from_slice(known.text().as_bytes());
                bytes.extend_from_slice(&[0, 0]);
            }
            guest.write(Va::new(reply.value), &bytes)?;
            *state.names = reply.value;
            address(reply.value, name).map(Step::Done)
        }
    }
}

/// D3DXGetVertexShaderProfile。
pub struct VertexProfile;

/// D3DXGetPixelShaderProfile。
pub struct PixelProfile;

macro_rules! profiles {
    ($($name:ident => $vertex:literal),+) => {$(
        impl Operation for $name {
            type Args = (ComObject,);
            type State<'a> = Naming<'a>;
            type Ask = Need;
            type Next = Named;

            /// # 契約
            /// - 拒む: 方法の番地を読めなければ access violation
            /// - 後: 装置が NULL なら NULL を返す。他は GetDeviceCaps の呼び出し @test(tests::the_names_are_placed_once)
            fn start(mut state: Naming<'_>, (device,): (ComObject,)) -> Result<Step<Need, Named>, Halt> {
                ask(&mut state, device, $vertex)
            }

            /// # 契約
            /// - 後: 失敗の HRESULT と名前の無い版は NULL、他は名前の文字列の番地。同じ名前は同じ番地 @test(tests::the_names_are_placed_once)
            fn resume(state: Naming<'_>, next: Named, reply: Returned) -> Result<Step<Need, Named>, Halt> {
                answered(state, next, reply)
            }
        }
    )+};
}

profiles!(VertexProfile => true, PixelProfile => false);
