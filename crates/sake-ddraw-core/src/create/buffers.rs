//! 頂点バッファと実行バッファを作る関数: ゲストのページを頼み、区画を頼んでから表に入れる。

use sake_raster::fixed3d::fvf_stride;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::NewFace;
use crate::borrow::Surfaces;
use crate::buffers::Run;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_INVALIDVERTEXFORMAT, DD_OK, E_INVALIDARG};
use crate::device7::broken;
use crate::execute::calls::DESC_SIZE;
use crate::faces::Direct3dVersion;
use crate::held::{VertexBuffer7, VertexBufferVersion};
use crate::making::{Build, Built};
use crate::objects::Kind;
use crate::planes::Owner;
use crate::scene::ExecuteBuffer;

#[cfg(test)]
mod tests;

/// 実行バッファの記述の、「dwBufferSize を指定した」。
const BUFSIZE: u32 = 1;

/// D3DVERTEXBUFFERDESC の dwCaps・dwFVF・dwNumVertices と、作る先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Vertices {
    maker: u32,
    version: VertexBufferVersion,
    caps: u32,
    fvf: u32,
    numverts: u32,
    out: Va,
}

/// 作る途中の物。
#[derive(Clone, Copy, Debug, Save)]
pub enum Wanted {
    /// 頂点バッファ。
    Vertices(Vertices),
    /// 大きさ `size` の実行バッファ。
    Execute {
        /// 中身の大きさ。
        size: u32,
        /// 番地を書く所。
        out: Va,
    },
}

/// 頼みを待つ間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub enum Buffering {
    /// ページを待つ。
    Pages(Wanted),
    /// 区画を待つ。
    Object(Wanted, u32),
}

type Built7 = Result<Step<Build, Buffering>, Halt>;

/// `value` で終える。
const fn answer(value: u32) -> Built7 {
    Ok(Step::Done(Answer::new(value)))
}

/// 中身のページを頼む。
const fn pages(bytes: u32, wanted: Wanted) -> Built7 {
    Ok(Step::Ask(Build::Pages(bytes), Buffering::Pages(wanted)))
}

/// `form` の頂点の中身のページを頼む。
fn sized(form: Vertices) -> Built7 {
    // 位置の無い FVF (大きさ 0) も作る (実機: d3d7vb.golden)。
    let bytes = Run { count: form.numverts, stride: fvf_stride(form.fvf) }.bytes();
    pages(bytes.ok_or(Halt::Refused(DdrawCase::VertexBufferTooLarge.into()))?, Wanted::Vertices(form))
}

/// ゲストの D3DVERTEXBUFFERDESC を読む。
fn read_form(state: &mut Surfaces<'_>, desc: Va, (maker, version, out): (u32, VertexBufferVersion, Va)) -> Result<Vertices, Halt> {
    let [_, caps, fvf, numverts] = state.words(desc)?;
    Ok(Vertices { maker, version, caps, fvf, numverts, out })
}

/// ページの後は区画を、区画の後は中身を入れる。
fn next(mut state: Surfaces<'_>, buffering: Buffering, built: &Built) -> Built7 {
    match (buffering, built) {
        (Buffering::Pages(wanted), Built::Pages(backing)) => {
            let face = match wanted {
                Wanted::Vertices(form) => NewFace::VertexBuffer(form.version),
                Wanted::Execute { .. } => NewFace::ExecuteBuffer,
            };
            Ok(Step::Ask(Build::Object(face), Buffering::Object(wanted, backing.pixels)))
        }
        (Buffering::Object(Wanted::Vertices(Vertices { maker, version, caps, fvf, numverts, out }), memory), &Built::Object(at)) => {
            // Direct3D 6 の頂点バッファは DirectDraw の参照を持たない (実機: d3d6vb.golden の root)。
            let refs = u32::from(matches!(version, VertexBufferVersion::Seventh));
            state.table.retain(ComObject(maker), refs)?;
            state.table.insert(at, Kind::VertexBuffer7(VertexBuffer7 { owner: Owner { face: maker, refs }, fvf, numverts, memory, caps, version, optimized: false }));
            state.put_words(out, &[at])?;
            answer(DD_OK)
        }
        (Buffering::Object(Wanted::Execute { size, out }, memory), &Built::Object(at)) => {
            state.table.insert(at, Kind::ExecuteBuffer(Box::new(ExecuteBuffer { memory, size, locked: false, data: [0; 12] })));
            state.put_words(out, &[at])?;
            answer(DD_OK)
        }
        (Buffering::Pages(_) | Buffering::Object(..), Built::Screen(_) | Built::Freed | Built::Pages(_) | Built::Object(_)) => Err(broken("バッファ作りの頼みと答えが合わない")),
    }
}

/// IDirect3D7::CreateVertexBuffer。頂点の数 0 と、IDirectDraw・2 から求めた IDirect3D7 は E_INVALIDARG。
///
/// # 契約
/// - 拒む: IDirect3D7 でない、読めない記述、大きさが 32 ビットに収まらないなら扱わない使い方
/// - 後: 参照 1 の頂点バッファを作り、IDirect3D7 の持ち主の参照を一つ増やして番地を書き DD_OK @test(ddraw_vertex_buffers_ask_for_their_bytes) @test(sake::guests d3d7vb::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
pub struct CreateVertexBuffer7;

impl Operation for CreateVertexBuffer7 {
    type Args = (ComObject, Va, Va, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Build;
    type Next = Buffering;

    fn start(mut state: Surfaces<'_>, (this, desc, out, _unused): Self::Args) -> Built7 {
        let &Kind::Direct3d { owner: maker, version: Direct3dVersion::Seventh } = state.table.kind(this.0)? else { return Err(Halt::Refused(DdrawCase::NotDirect3d7.into())) };
        // 実機: IDirectDraw・2 から求めた IDirect3D7 は頂点バッファを作れない (ddshare.golden の vertices)。
        if !state.table.draw_version(maker)?.held() {
            return answer(E_INVALIDARG);
        }
        let form = read_form(&mut state, desc, (maker, VertexBufferVersion::Seventh, out))?;
        if form.numverts == 0 {
            return answer(E_INVALIDARG);
        }
        sized(form)
    }

    fn resume(state: Surfaces<'_>, buffering: Buffering, built: Built) -> Built7 {
        next(state, buffering, &built)
    }
}

/// IDirect3D3::CreateVertexBuffer。頂点の数 0 は E_INVALIDARG、FVF 0 は D3DERR_INVALIDVERTEXFORMAT で、どちらも NULL を書く。
/// 実機は dwSize とフラグを確かめない (d3d6vb.golden の size・flags)。
///
/// # 契約
/// - 後: 参照 1 の頂点バッファを作り、DirectDraw の参照は増やさず番地を書いて DD_OK @test(ddraw_vertex_buffers_ask_for_their_bytes) @test(sake::guests d3d6vb::the_default_host_matches_windows)
pub struct CreateVertexBuffer3;

impl Operation for CreateVertexBuffer3 {
    type Args = (ComObject, Va, Va, Flags, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Build;
    type Next = Buffering;

    fn start(mut state: Surfaces<'_>, (this, desc, out, _flags, _unused): Self::Args) -> Built7 {
        let &Kind::Direct3d { owner: maker, version: Direct3dVersion::Third } = state.table.kind(this.0)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
        let form = read_form(&mut state, desc, (maker, VertexBufferVersion::First, out))?;
        let refused = match (form.numverts, form.fvf) {
            (0, _) => E_INVALIDARG,
            (_, 0) => D3DERR_INVALIDVERTEXFORMAT,
            _ => return sized(form),
        };
        state.put_words(out, &[0])?;
        answer(refused)
    }

    fn resume(state: Surfaces<'_>, buffering: Buffering, built: Built) -> Built7 {
        next(state, buffering, &built)
    }
}

/// IDirect3DDevice::CreateExecuteBuffer。大きさだけを指定した記述を受ける。
///
/// # 契約
/// - 拒む: Direct3D 6 までの装置でない、大きさだけを指定したのでない記述、大きさ 0、集約は扱わない使い方
/// - 後: 参照 1 の実行バッファを作り、番地を書いて DD_OK @test(ddraw_execute_buffers_take_only_a_size) @test(sake::guests d3d1exec::the_default_host_matches_windows)
pub struct CreateExecuteBuffer;

impl Operation for CreateExecuteBuffer {
    type Args = (ComObject, Va, Va, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Build;
    type Next = Buffering;

    fn start(mut state: Surfaces<'_>, (this, desc, out, outer): Self::Args) -> Built7 {
        let core = state.table.core_of(this.0);
        state.table.early(core)?;
        let [length, flags, caps, size, data] = state.words(desc)?;
        if [length, flags, caps, data, outer.0] != [DESC_SIZE, BUFSIZE, 0, 0, 0] || size == 0 {
            return Err(Halt::Refused(DdrawCase::OtherExecuteBuffer.into()));
        }
        pages(size, Wanted::Execute { size, out })
    }

    fn resume(state: Surfaces<'_>, buffering: Buffering, built: Built) -> Built7 {
        next(state, buffering, &built)
    }
}
