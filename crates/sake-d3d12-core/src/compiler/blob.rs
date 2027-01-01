//! ID3DBlob: Direct3D の DLL が結果のバイト列を渡す COM のオブジェクト。
//!
//! 同じ IID と同じ方法のオブジェクトを d3dcompiler_47・d3d10・d3d12・d3dx9 (ID3DXBuffer) が作るので、表はここの一つだけである。
//! 区画とヒープのブロックを作る・消すのは殻で、[`NewBlob`]・[`EmptyBlob`]・[`FreeBlob`] で頼む。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::cases::D3dcompilerCase;

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
pub const IID_IUNKNOWN: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
/// IID_ID3DBlob。
const IID_ID3DBLOB: [u8; 16] = [0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02];

/// ID3DBlob の中身 (プロセスのヒープのブロック)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blob {
    /// ブロックの先頭。
    pub data: u32,
    /// バイト数。
    pub size: u32,
}

/// 生きている ID3DBlob の表。区画の番地から、参照の数と中身を引く。
#[derive(Debug, Default, Save)]
pub struct Blobs {
    /// 区画の番地ごとの、参照の数と中身。
    live: BTreeMap<u32, (u32, Blob)>,
}

/// 参照を一つ減らした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Released {
    /// 残りの数。
    pub left: u32,
    /// 消えたなら、その中身。
    pub gone: Option<Blob>,
}

impl Blobs {
    /// 区画 `address` の新しいオブジェクトを、参照 1 で覚える。
    ///
    /// # 契約
    /// - 後: `address` は `blob` を持つ参照 1 のオブジェクト @test(blobs_follow_a_model) @kani(d3dcompiler_blob_contents)
    pub fn adopt(&mut self, address: u32, blob: Blob) {
        self.live.insert(address, (1, blob));
    }

    /// `address` のオブジェクトの中身。
    ///
    /// # 契約
    /// - 後: 覚えた番地だけが中身を答える @test(blobs_follow_a_model) @kani(d3dcompiler_blob_contents)
    ///
    /// # Errors
    /// 生きている ID3DBlob のポインタでない。
    pub fn blob(&self, address: u32) -> Result<Blob, Halt> {
        self.live.get(&address).map(|(_, blob)| *blob).ok_or(Halt::Refused(D3dcompilerCase::NotBlob.into()))
    }

    /// 参照を一つ増やした後の数。
    ///
    /// # 契約
    /// - 後: 増やした後の数 @test(blobs_follow_a_model)
    ///
    /// # Errors
    /// 生きている ID3DBlob のポインタでない。数があふれる。
    pub fn retain(&mut self, address: u32) -> Result<u32, Halt> {
        let (refs, _) = self.live.get_mut(&address).ok_or(Halt::Refused(D3dcompilerCase::NotBlob.into()))?;
        *refs = refs.checked_add(1).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らし、0 になったら表から外す。
    ///
    /// # 契約
    /// - 後: 残りの数と、0 になったなら外した中身 @test(blobs_follow_a_model)
    ///
    /// # Errors
    /// 生きている ID3DBlob のポインタでない。
    pub fn release(&mut self, address: u32) -> Result<Released, Halt> {
        let (refs, blob) = self.live.get_mut(&address).ok_or(Halt::Refused(D3dcompilerCase::NotBlob.into()))?;
        let left = refs.checked_sub(1).ok_or(Halt::Broken(Broken::State("参照の数が 0 の ID3DBlob")))?;
        *refs = left;
        let gone = (left == 0).then_some(*blob);
        if gone.is_some() {
            self.live.remove(&address);
        }
        Ok(Released { left, gone })
    }
}

/// この中身の、参照 1 の ID3DBlob を作り、そのポインタを返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewBlob(pub Vec<u8>);

impl Ask for NewBlob {
    type Reply = u32;
}

/// このバイト数の、中身を書いていない参照 1 の ID3DBlob を作り、ポインタを返す頼み。ヒープのブロックを取れなければ `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyBlob(pub u32);

impl Ask for EmptyBlob {
    type Reply = Option<u32>;
}

/// 消えた ID3DBlob の中身のブロックと区画を返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreeBlob {
    /// 区画の番地。
    pub address: u32,
    /// 中身。
    pub blob: Blob,
}

impl Ask for FreeBlob {
    type Reply = ();
}

/// 処理の関数の借りる状態。
pub struct State<'a> {
    /// ID3DBlob の表。
    pub blobs: &'a mut Blobs,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 照会 `wanted` が ID3DBlob の持つインターフェイスか。
///
/// # 契約
/// - 後: IUnknown と ID3DBlob だけが真 @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_interfaces)
#[must_use]
pub fn answers(wanted: &[u8; 16]) -> bool {
    *wanted == IID_IUNKNOWN || *wanted == IID_ID3DBLOB
}

/// ID3DBlob::QueryInterface。
///
/// # 契約
/// - 後: 先に出力先へ NULL を書いてから IID を読む。IUnknown と ID3DBlob は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL のまま E_NOINTERFACE。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests asmps10::the_default_host_matches_windows)
///
/// # Errors
/// ID3DBlob でないポインタ。出力先に書けないか IID を読めない。
pub fn query_interface(mut state: State<'_>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    state.blobs.blob(this.0)?;
    state.guest.write(out.at(), &out.encoded(0))?;
    let wanted = state.guest.read(iid)?;
    if !answers(&wanted) {
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.blobs.retain(this.0)?;
    state.guest.write(out.at(), &out.encoded(this.0))?;
    Ok(Answer::new(S_OK))
}

/// ID3DBlob::AddRef。
///
/// # 契約
/// - 後: 参照を一つ増やした後の数。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
///
/// # Errors
/// ID3DBlob でないポインタ。数があふれる。
pub fn add_ref(blobs: &mut Blobs, (this,): (ComObject,)) -> Result<Answer, Halt> {
    blobs.retain(this.0).map(Answer::new)
}

/// ID3DBlob::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = &'a mut Blobs;
    type Ask = FreeBlob;
    type Next = u32;

    /// # 契約
    /// - 後: 参照を一つ減らした残り。0 なら中身のブロックと区画を空ける。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
    fn start(blobs: &mut Blobs, (this,): (ComObject,)) -> Result<Step<FreeBlob, u32>, Halt> {
        let Released { left, gone } = blobs.release(this.0)?;
        Ok(match gone {
            Some(blob) => Step::Ask(FreeBlob { address: this.0, blob }, left),
            None => Step::Done(Answer::new(left)),
        })
    }

    fn resume(_: &mut Blobs, left: u32, (): ()) -> Result<Step<FreeBlob, u32>, Halt> {
        Ok(Step::Done(Answer::new(left)))
    }
}

/// ID3DBlob::GetBufferPointer。
///
/// # 契約
/// - 後: 中身の先頭の番地 (大きさ 0 でも NULL でない)。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
///
/// # Errors
/// ID3DBlob でないポインタ。
pub fn get_buffer_pointer(blobs: &mut Blobs, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(blobs.blob(this.0)?.data))
}

/// ID3DBlob::GetBufferSize。
///
/// # 契約
/// - 後: 作ったときに頼まれたバイト数。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
///
/// # Errors
/// ID3DBlob でないポインタ。
pub fn get_buffer_size(blobs: &mut Blobs, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(blobs.blob(this.0)?.size))
}
