//! D3DXSaveSurfaceToFileInMemory と D3DXSaveTextureToFileInMemory: 面かテクスチャの画素を画像ファイルにして ID3DXBuffer で返す。
//!
//! 呼ぶ順は Windows と同じ (guest/d3dxsave.golden)。面は GetDesc、読むだけの LockRect、AddRef、GetDesc、UnlockRect、Release。
//! テクスチャは GetType、段 0 の GetLevelDesc (DDS は GetLevelCount も) の後、書く段を順に取ってロックし、下の段から解いて、上の段から
//! もう一度 Release する。ファイルの作り方は [`crate::save`] にある。

use sake_core::end::Broken;
use sake_geom::{Rect, Size};
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::outside::INVALIDCALL;
use super::{Math, Need, method, read_words, refused};
use crate::address::extent;
use crate::cases::D3dx9Case;

mod file;
#[cfg(test)]
mod tests;

/// D3DLOCK_READONLY と D3DLOCK_NOSYSLOCK。
const READ_LOCK: u32 = 0x810;
/// 段の数の上限 (辺が 32768 まで)。
const LEVELS: u32 = 16;
/// D3DXIMAGE_FILEFORMAT の最後の値 (PFM)。
const LAST_FILE_FORMAT: u32 = 8;
/// D3DRTYPE_TEXTURE。
const TEXTURE: u32 = 3;
/// IUnknown の表の欄。
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
/// IDirect3DTexture9 の方法の番号。
const GET_TYPE: u32 = 10;
const GET_LEVEL_COUNT: u32 = 13;
const GET_LEVEL_DESC: u32 = 17;
const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の方法の番号。
const GET_DESC: u32 = 12;
const LOCK_RECT: u32 = 13;
const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 8 * 4;

/// ロックした段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    /// 面。
    surface: u32,
    /// D3DFORMAT。
    format: u32,
    /// 読む大きさ。
    size: Size<u32>,
    /// 読み始める番地。
    bits: u32,
    /// 行の間。
    pitch: u32,
}

/// 保存の呼び出しの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Saving {
    /// 面かテクスチャ。
    object: u32,
    /// ID3DXBuffer を書く先。
    out: Va,
    /// D3DXIMAGE_FILEFORMAT。
    file: u32,
    /// 読む矩形の番地 (NULL は全体)。
    rect: Va,
    /// 次に戻る所。
    at: At,
    /// 書く段の数。面の保存は 0。
    levels: u32,
    /// 今の段。
    level: u32,
    /// 取った段。
    held: Vec<Held>,
    /// 呼び出しの答え。
    answer: u32,
}

/// 頼んだこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum At {
    /// テクスチャの GetType。
    Kind,
    /// GetLevelDesc。
    Described,
    /// GetLevelCount。
    Counted,
    /// GetSurfaceLevel。
    Surfaced,
    /// 面の一度目の GetDesc。
    Desc,
    /// LockRect。
    Locked,
    /// AddRef。
    Referenced,
    /// 最後のエラーを置く。
    Noted,
    /// 面の二度目の GetDesc。
    Again,
    /// ID3DXBuffer を書く。
    Written,
    /// UnlockRect。
    Unlocked,
    /// ロックに対する Release。
    Released,
    /// GetSurfaceLevel に対する Release。
    Dropped,
}

type Next = Result<Step<Need, Saving>, Halt>;

/// D3DXSaveSurfaceToFileInMemory。
pub struct SaveSurface;

/// D3DXSaveTextureToFileInMemory。
pub struct SaveTexture;

impl Operation for SaveSurface {
    type Args = (Va, Flags, ComObject, Va, Va);
    type State<'a> = Math<'a>;
    type Ask = Need;
    type Next = Saving;

    /// # 契約
    /// - 後: 出力先か面が NULL なら D3DERR_INVALIDCALL。他は面の GetDesc を呼ぶ @test(tests::a_surface_is_locked_saved_and_released)
    fn start(mut state: Math<'_>, (out, Flags(file), surface, _, rect): Self::Args) -> Next {
        if out.get() == 0 || surface.0 == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let mut saving = Saving::new(surface.0, out, file, rect, 0, At::Desc);
        saving.held.push(Held { surface: surface.0, ..Held::default() });
        describe(&mut state.guest, saving)
    }

    /// # 契約
    /// - 後: 次の頼みか答え @test(tests::a_surface_is_locked_saved_and_released)
    fn resume(state: Math<'_>, next: Saving, reply: Returned) -> Next {
        resumed(state, next, &reply)
    }
}

impl Operation for SaveTexture {
    type Args = (Va, Flags, ComObject, Va);
    type State<'a> = Math<'a>;
    type Ask = Need;
    type Next = Saving;

    /// # 契約
    /// - 拒む: 測っていないファイルの形式は `UnmeasuredFileFormat`
    /// - 後: 出力先かテクスチャが NULL なら D3DERR_INVALIDCALL。他は GetType を呼ぶ @test(tests::a_missing_object_is_refused)
    fn start(mut state: Math<'_>, (out, Flags(file), texture, _): Self::Args) -> Next {
        if out.get() == 0 || texture.0 == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        if crate::save::Container::of(file).is_none() {
            return Err(refused(D3dx9Case::UnmeasuredFileFormat));
        }
        let saving = Saving::new(texture.0, out, file, Va::new(0), 1, At::Kind);
        call(&mut state.guest, texture.0, GET_TYPE, Vec::new(), saving)
    }

    /// # 契約
    /// - 後: 次の頼みか答え @test(tests::a_missing_object_is_refused)
    fn resume(state: Math<'_>, next: Saving, reply: Returned) -> Next {
        resumed(state, next, &reply)
    }
}

impl Saving {
    const fn new(object: u32, out: Va, file: u32, rect: Va, levels: u32, at: At) -> Self {
        Self { object, out, file, rect, at, levels, level: 0, held: Vec::new(), answer: 0 }
    }

    const fn of_texture(&self) -> bool {
        self.levels != 0
    }

    fn current(&mut self) -> Result<&mut Held, Halt> {
        let level = host_len(self.level);
        self.held.get_mut(level).ok_or(Halt::Broken(Broken::State("取っていない段")))
    }
}

/// `object` の方法 `number` を呼んで、`saving.at` で待つ。
fn call(guest: &mut Guest<'_>, object: u32, number: u32, rest: Vec<Argument>, saving: Saving) -> Next {
    let target = method(guest, object, number)?;
    let mut args = vec![Argument::Value(object)];
    args.extend(rest);
    Ok(Step::Ask(Need::Call(Invoke { target, args }), saving))
}

fn word(reply: &Returned, at: usize) -> Result<u32, Halt> {
    let bytes = reply.blocks.first().and_then(|block| block.as_chunks::<4>().0.get(at));
    bytes.map(|bytes| u32::from_le_bytes(*bytes)).ok_or(Halt::Broken(Broken::State("面に渡した中身が戻っていない")))
}

/// 今の段の面の方法を呼んで `at` で待つ。
fn on_surface(guest: &mut Guest<'_>, mut saving: Saving, number: u32, rest: Vec<Argument>, at: At) -> Next {
    let surface = saving.current()?.surface;
    call(guest, surface, number, rest, Saving { at, ..saving })
}

fn describe(guest: &mut Guest<'_>, saving: Saving) -> Next {
    let at = saving.at;
    on_surface(guest, saving, GET_DESC, vec![Argument::Block(vec![0; DESC_BYTES])], at)
}

fn surface_level(guest: &mut Guest<'_>, saving: Saving) -> Next {
    let args = vec![Argument::Value(saving.level), Argument::Block(vec![0; 4])];
    call(guest, saving.object, GET_SURFACE_LEVEL, args, Saving { at: At::Surfaced, ..saving })
}

fn unlock(guest: &mut Guest<'_>, saving: Saving) -> Next {
    on_surface(guest, saving, UNLOCK_RECT, Vec::new(), At::Unlocked)
}

fn drop_level(guest: &mut Guest<'_>, saving: Saving) -> Next {
    on_surface(guest, saving, RELEASE, Vec::new(), At::Dropped)
}

/// 待っていた頼みが済んだ続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めないか、測っていない失敗なら止める
/// - 後: 次の頼みか、呼び出しの答え @test(tests::a_surface_is_locked_saved_and_released)
fn resumed(mut state: Math<'_>, mut saving: Saving, reply: &Returned) -> Next {
    let failed = reply.value.cast_signed() < 0;
    let guest = &mut state.guest;
    match saving.at {
        At::Kind => {
            if reply.value != TEXTURE {
                return Err(refused(D3dx9Case::UnmeasuredSavedTexture));
            }
            let args = vec![Argument::Value(0), Argument::Block(vec![0; DESC_BYTES])];
            call(guest, saving.object, GET_LEVEL_DESC, args, Saving { at: At::Described, ..saving })
        }
        At::Described => {
            if crate::save::Container::of(saving.file) == Some(crate::save::Container::Dds) {
                call(guest, saving.object, GET_LEVEL_COUNT, Vec::new(), Saving { at: At::Counted, ..saving })
            } else {
                surface_level(guest, saving)
            }
        }
        At::Counted => {
            if reply.value == 0 || reply.value > LEVELS {
                return Err(refused(D3dx9Case::UnmeasuredSavedTexture));
            }
            surface_level(guest, Saving { levels: reply.value, ..saving })
        }
        At::Surfaced => {
            if failed {
                return Err(refused(D3dx9Case::UnmeasuredSavedTexture));
            }
            saving.held.push(Held { surface: word(reply, 0)?, ..Held::default() });
            describe(guest, Saving { at: At::Desc, ..saving })
        }
        At::Desc => lock(guest, saving, reply),
        At::Locked => {
            if failed {
                return Err(refused(D3dx9Case::UnlockableSurface));
            }
            let held = saving.current()?;
            held.pitch = word(reply, 0)?;
            held.bits = word(reply, 1)?;
            on_surface(guest, saving, ADD_REF, Vec::new(), At::Referenced)
        }
        // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxsave.golden)。
        At::Referenced => Ok(Step::Ask(Need::Note(WinError::MOD_NOT_FOUND), Saving { at: At::Noted, ..saving })),
        At::Noted => referenced(state, saving),
        At::Again => file::write(state, saving),
        At::Written => unlock(guest, saving),
        At::Unlocked => on_surface(guest, saving, RELEASE, Vec::new(), At::Released),
        At::Released => match saving.level.checked_sub(1) {
            Some(level) => unlock(guest, Saving { level, ..saving }),
            None if saving.of_texture() => drop_level(guest, saving),
            None => Ok(Step::Done(Answer::new(saving.answer))),
        },
        At::Dropped => {
            let level = saving.level.saturating_add(1);
            if level < saving.levels { drop_level(guest, Saving { level, ..saving }) } else { Ok(Step::Done(Answer::new(saving.answer))) }
        }
    }
}

/// 面の一度目の GetDesc の後。矩形を確かめてロックする。
fn lock(guest: &mut Guest<'_>, mut saving: Saving, reply: &Returned) -> Next {
    let [format, width, height] = [word(reply, 0)?, word(reply, 6)?, word(reply, 7)?];
    let whole = Rect { left: 0, top: 0, right: width, bottom: height };
    let rect = if saving.rect.get() == 0 {
        whole
    } else {
        let [left, top, right, bottom] = read_words(guest, saving.rect)?;
        Rect { left, top, right, bottom }
    };
    if rect.left > rect.right || rect.top > rect.bottom || rect.right > width || rect.bottom > height {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    // 面の全体は、矩形を渡されていても NULL でロックする。
    let given = if rect == whole { Argument::Value(0) } else { Argument::Block([rect.left, rect.top, rect.right, rect.bottom].iter().flat_map(|side| side.to_le_bytes()).collect()) };
    let held = saving.current()?;
    held.format = format;
    held.size = extent(rect);
    let args = vec![Argument::Block(vec![0; 8]), given, Argument::Value(READ_LOCK)];
    on_surface(guest, saving, LOCK_RECT, args, At::Locked)
}

/// 段をロックして AddRef した後。
fn referenced(mut state: Math<'_>, saving: Saving) -> Next {
    if !saving.of_texture() {
        if saving.file > LAST_FILE_FORMAT {
            return unlock(&mut state.guest, Saving { answer: INVALIDCALL, ..saving });
        }
        if crate::save::Container::of(saving.file).is_none() {
            return Err(refused(D3dx9Case::UnmeasuredFileFormat));
        }
        return describe(&mut state.guest, Saving { at: At::Again, ..saving });
    }
    let level = saving.level.saturating_add(1);
    if level < saving.levels {
        return surface_level(&mut state.guest, Saving { level, ..saving });
    }
    file::write(state, saving)
}
