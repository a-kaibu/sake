//! d3dcompiler_47.dll の、シェーダーの入れ物を扱う関数: 部品を取り出す・置く・剥がす関数と D3DCreateBlob。
//!
//! 入れ物の確かめ方は [`super::container`]、部品の選び方は [`sake_shader::part`] にある。

use sake_num::host_len;
use sake_save::Save;
use sake_shader::container::{Chunk, Container};
use sake_shader::dxbc::assemble;
use sake_shader::part::{Part, Tag, part, settable, stripped};
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blob::{EmptyBlob, NewBlob};
use super::container::{E_FAIL, content, open};
use super::{BLOB_HEAD, BlobAsk, INVALID_CALL, blob_refused};

/// S_OK。
const S_OK: u32 = 0;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// ID3DBlob を作った後の続き: 書く出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Giving {
    /// 出力先。
    out: WordOut,
}

/// 一手の結果。
type Moved = Result<Step<NewBlob, Giving>, Halt>;

/// `bytes` の ID3DBlob を作って `out` へ書くことを頼む。
const fn give(bytes: Vec<u8>, out: WordOut) -> Step<NewBlob, Giving> {
    Step::Ask(NewBlob(bytes), Giving { out })
}

/// 答え `value` で終わる。
const fn done(value: u32) -> Moved {
    Ok(Step::Done(Answer::new(value)))
}

/// 作った ID3DBlob `blob` を出力先へ書いて S_OK。
fn given(guest: &mut Guest<'_>, Giving { out }: Giving, blob: u32) -> Moved {
    guest.write(out.at(), &out.encoded(blob))?;
    done(S_OK)
}

/// 入れ物 `from` の区画 `chunks` と、あれば最後に `added` を入れた新しい入れ物を `out` へ渡す。
fn give_container(guest: &mut Guest<'_>, from: &Container, chunks: &[Chunk], added: Option<(Tag, Vec<u8>)>, out: WordOut) -> Moved {
    let mut contents = Vec::new();
    for chunk in chunks {
        contents.push((chunk.tag, content(from, guest, *chunk)?));
    }
    contents.extend(added);
    let parts: Vec<(Tag, &[u8])> = contents.iter().map(|(tag, content)| (*tag, content.as_slice())).collect();
    let made = assemble(&parts).ok_or(Halt::Exhausted(kome::Resource::BackingBytes))?;
    Ok(give(made, out))
}

/// 部品を取り出す引数。
struct Taking {
    /// 入れ物。
    data: Va,
    /// 入れ物のバイト数。
    size: u32,
    /// 部品の番号。
    number: u32,
    /// 旗。
    flags: u32,
    /// 出力先。
    out: WordOut,
}

/// 入れ物から部品を取り出す。
///
/// # 契約
/// - 後: NULL の出力先・立っている旗・壊れた入れ物・知らない番号は D3DERR_INVALIDCALL、検査和の違いと無い部品は E_FAIL で、出力先は元のまま。部品があれば ID3DBlob と S_OK @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
fn take_part(guest: &mut Guest<'_>, Taking { data, size, number, flags, out }: Taking) -> Moved {
    if out.at().get() == 0 || flags != 0 {
        return done(INVALID_CALL);
    }
    let container = match open(guest, data, size)? {
        Ok(container) => container,
        Err(value) => return done(value),
    };
    match part(number) {
        None => done(INVALID_CALL),
        Some(Part::Raw(tag)) => {
            let Some(chunk) = container.find(&[tag]) else { return done(E_FAIL) };
            Ok(give(content(&container, guest, chunk)?, out))
        }
        Some(Part::Boxed(wanted)) => {
            let chosen: Option<Vec<Chunk>> = wanted.iter().map(|tags| container.find(tags)).collect();
            let Some(chosen) = chosen else { return done(E_FAIL) };
            give_container(guest, &container, &chosen, None, out)
        }
    }
}

/// D3DGetBlobPart — 入れ物の部品を取り出す。
pub struct GetBlobPart;

impl Operation for GetBlobPart {
    type Args = (Va, ByteSize, Number, Flags, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Giving;

    /// # 契約
    /// - 後: [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (data, size, number, flags, out): Self::Args) -> Moved {
        take_part(&mut guest, Taking { data, size: size.0, number: number.0, flags: flags.0, out })
    }

    fn resume(mut guest: Guest<'_>, giving: Giving, blob: u32) -> Moved {
        given(&mut guest, giving, blob)
    }
}

/// 番号の決まった部品を取り出す関数の、番号。
pub trait Fixed {
    /// D3D_BLOB_PART の番号。
    const NUMBER: u32;
}

/// D3DGetInputSignatureBlob。
pub struct InputSignature;
impl Fixed for InputSignature {
    const NUMBER: u32 = 0;
}

/// D3DGetOutputSignatureBlob。
pub struct OutputSignature;
impl Fixed for OutputSignature {
    const NUMBER: u32 = 1;
}

/// D3DGetInputAndOutputSignatureBlob。
pub struct BothSignatures;
impl Fixed for BothSignatures {
    const NUMBER: u32 = 2;
}

/// D3DGetDebugInfo (SDBG)。
pub struct DebugInfo;
impl Fixed for DebugInfo {
    const NUMBER: u32 = 5;
}

/// 番号の決まった部品を取り出す関数。
pub struct GetPart<P>(core::marker::PhantomData<P>);

impl<P: Fixed> Operation for GetPart<P> {
    type Args = (Va, ByteSize, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Giving;

    /// # 契約
    /// - 後: 番号 [`Fixed::NUMBER`] の [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (data, size, out): Self::Args) -> Moved {
        take_part(&mut guest, Taking { data, size: size.0, number: P::NUMBER, flags: 0, out })
    }

    fn resume(mut guest: Guest<'_>, giving: Giving, blob: u32) -> Moved {
        given(&mut guest, giving, blob)
    }
}

/// D3DSetBlobPart — 自分の情報 (PRIV) かデバッグの名前 (ILDN) を置いた入れ物を作る。
pub struct SetBlobPart;

impl Operation for SetBlobPart {
    type Args = (Va, ByteSize, Number, Flags, Va, ByteSize, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Giving;

    /// # 契約
    /// - 後: NULL の出力先・立っている旗・置けない番号・NULL か 0 バイトの中身・壊れた入れ物は D3DERR_INVALIDCALL (引数を検査和より先に確かめる)、検査和の違いは E_FAIL で、出力先は元のまま。他は、置く印の区画を全て除いて最後に置いた入れ物と S_OK。残す区画は、同じ印が並べばどれも最初のものの中身になる @test(sake::guests d3dstrip::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (data, size, number, flags, added, length, out): Self::Args) -> Moved {
        let Some(tag) = settable(number.0) else { return done(INVALID_CALL) };
        if out.at().get() == 0 || flags.0 != 0 || added.get() == 0 || length.0 == 0 {
            return done(INVALID_CALL);
        }
        let container = match open(&mut guest, data, size.0)? {
            Ok(container) => container,
            Err(value) => return done(value),
        };
        let added = guest.read_vec(added, host_len(length.0))?;
        // Windows は残す区画を印で引き直すので、同じ印の二つ目からの区画も最初の区画の中身になる。
        let mut kept: Vec<Chunk> = Vec::new();
        for chunk in &container.chunks {
            if chunk.tag != tag && let Some(first) = container.find(&[chunk.tag]) {
                kept.push(first);
            }
        }
        give_container(&mut guest, &container, &kept, Some((tag, added)), out)
    }

    fn resume(mut guest: Guest<'_>, giving: Giving, blob: u32) -> Moved {
        given(&mut guest, giving, blob)
    }
}

/// D3DStripShader — 旗の区画を剥がした入れ物を作る。
pub struct StripShader;

impl Operation for StripShader {
    type Args = (Va, ByteSize, Flags, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Giving;

    /// # 契約
    /// - 後: NULL の出力先は (引数の中で最初に確かめて) E_FAIL、壊れた入れ物は D3DERR_INVALIDCALL、検査和の違いは E_FAIL で、出力先は元のまま。他は、残る区画を並びのまま入れた入れ物と S_OK @test(sake::guests d3dstrip::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (data, size, flags, out): Self::Args) -> Moved {
        if out.at().get() == 0 {
            return done(E_FAIL);
        }
        let container = match open(&mut guest, data, size.0)? {
            Ok(container) => container,
            Err(value) => return done(value),
        };
        let mut kept = Vec::new();
        for &chunk in &container.chunks {
            if !stripped(flags.0, chunk.tag) {
                kept.push(chunk);
            }
        }
        give_container(&mut guest, &container, &kept, None, out)
    }

    fn resume(mut guest: Guest<'_>, giving: Giving, blob: u32) -> Moved {
        given(&mut guest, giving, blob)
    }
}

/// D3DCreateBlob — `size` バイトの、中身を書いていない ID3DBlob。
pub struct CreateBlob;

impl Operation for CreateBlob {
    type Args = (ByteSize, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = EmptyBlob;
    type Next = Giving;

    /// # 契約
    /// - 後: NULL の出力先は D3DERR_INVALIDCALL。取れない大きさは E_OUTOFMEMORY (最後のエラーは ERROR_NOT_ENOUGH_MEMORY、オブジェクトの頭を足してあふれる大きさなら元のまま) で、出力先は元のまま。取れれば参照 1 の ID3DBlob と S_OK で、最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
    fn start(_: Guest<'_>, (size, out): Self::Args) -> Result<Step<EmptyBlob, Giving>, Halt> {
        // x64 の SIZE_T は 32 ビットであふれないので、頭を足すと 4 GiB を超える大きさは sake が持てない量として止まる。
        if !out.is_narrow() && size.0.checked_add(BLOB_HEAD).is_none() {
            return Err(Halt::Exhausted(kome::Resource::BackingBytes));
        }
        Ok(match blob_refused(BlobAsk { size: size.0, out: out.at().get() }) {
            Some(refused) => Step::Done(Answer::new(refused)),
            None => Step::Ask(EmptyBlob(size.0), Giving { out }),
        })
    }

    fn resume(mut guest: Guest<'_>, Giving { out }: Giving, blob: Option<u32>) -> Result<Step<EmptyBlob, Giving>, Halt> {
        Ok(Step::Done(match blob {
            Some(blob) => {
                guest.write(out.at(), &out.encoded(blob))?;
                Answer::new(S_OK)
            }
            None => Answer::fail(WinError::NOT_ENOUGH_MEMORY, E_OUTOFMEMORY),
        }))
    }
}
