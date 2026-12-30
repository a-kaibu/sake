//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

use sake::end::End;
use sake::host::{FoldedPath, Transfer};
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{whole_bytes, issue};
use sake::win::kernel32::mapping::backed::SectionRead;
use sake::win::kernel32::mapping::sections;
use sake::win::leaf::{Finished, called};
use sake::win::step::ended;
use sake::win::{Answered, state, Outgoing, Pending, Reply, Whole};
use sake_kernel32_core::mapping::create::{self, Load};

/// ERROR_USER_MAPPED_FILE
pub(crate) const USER_MAPPED_FILE: WinError = WinError::code::<1224>();

/// ファイルを裏にする写像の中身の読み込みを出して、呼んだスレッドを待たせる。[`settled`] が答える。
///
/// # 契約
/// - 拒む: 要求か実体を作れないなら `End`
/// - 後: 中身の読み込みを出してスレッドを待たせる @test(sake::guests filemapro::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Handle, Load) -> Result<Reply, End>)]
pub(super) fn load_backed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, file: Handle, load: Load) -> Result<Reply, End> {
    let Some(Object::File(key)) = ctx.core().handles.get(file) else { return Err(state("写像のファイルのハンドルが無い")) };
    let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
    let (token, path) = (open.token(), open.path().clone());
    let Load { len, asked, protect, name } = load;
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Read { file: token, offset: 0, len: asked }), Some(key))? else {
        return Err(unsupported(api, Kernel32Case::FileMappingOutOfResources));
    };
    ctx.dll_mut().section_reads.insert(io, SectionRead { api: called(crate::TABLES, api)?, path: Some(path), len, asked, protect, name, writes: Vec::new() });
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Section, answer: None }))
}

/// `path` のディレクトリの下のファイルを裏にする写像があるか。
///
/// # 契約
/// - 後: 裏のファイルの道筋が `path` の下 (`path` そのものは除く) の写像があれば真 @test(sake::guests filemapro::the_default_host_matches_windows)
pub(crate) fn held_below(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> bool {
    let dll = ctx.dll();
    let backed = dll.mappings.sections.values().filter_map(|section| section.file.as_ref());
    backed.chain(dll.section_reads.values().filter_map(|read| read.path.as_ref())).any(|file| {
        file.parts().len() > path.parts().len() && file.parts().starts_with(path.parts())
    })
}

/// 写像の中身の読み込みが終端した。中身を実体に入れて写像を作り、答えを返す。ファイルはゲストのものなので閉じない。
///
/// # 契約
/// - 拒む: 覚えていない要求、読み込みの失敗か取消、実体を作れない、鍵かハンドルが尽きれば `End`
/// - 後: 中身と、読む間に同じファイルへ書いた内容を実体に入れ、新しい写像のハンドルと最後のエラー 0。読む間に同じ名前のオブジェクトができていればその答え @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みの記録を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Finished { io, file, outcome, data } = finished;
    let read = ctx.dll_mut().section_reads.remove(&io).ok_or(state("写像の無いファイルの読み込み"))?;
    {
        let (_, core, env) = ctx.parts();
        core.files.end(file, 0, None, env.host);
    }
    let Some(bytes) = whole_bytes(outcome, u64::from(read.asked), data)? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingReadFailed));
    };
    let load = Load { len: read.len, asked: read.asked, protect: read.protect, name: read.name };
    let written = std::iter::once((0, bytes)).chain(read.writes.iter().map(|(offset, data)| (*offset, data.bytes())));
    let (answer, made) = create::backed(sections(ctx), load, written).map_err(|halt| ended(read.api.name, halt))?;
    if let Some(key) = made {
        ctx.dll_mut().mappings.get_mut(key).ok_or(state("作った写像が無い"))?.file = read.path;
    }
    Ok(Answered { value: answer.value, error: answer.error.ok_or(state("写像の答えの最後のエラーが無い"))? })
}

/// 道筋 `path` のファイルを裏にする写像 (読み込みの途中のものも) のうち最も大きいものの大きさ。
///
/// # 契約
/// - 拒む: そのファイルを裏にする写像が無ければ `None`
/// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
#[must_use]
pub fn held(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> Option<u32> {
    let dll = ctx.dll();
    let mut largest = dll.mappings.largest_on(path);
    for read in dll.section_reads.values() {
        if read.path.as_ref() == Some(path) {
            largest = largest.max(Some(read.len));
        }
    }
    largest
}

/// 記憶域で `from` のファイルを `to` へ移した (`None` なら消した)。写像はファイルに付いていき、置き換わった `to` のファイルの写像は離れる。
///
/// # 契約
/// - 後: `from` を裏にする写像の裏の道筋は `to`。前に `to` を裏にしていた写像 (`from` と違うとき) は中身を保ってファイルから離れる (guest/filemapro.golden の move・replace・delete の still) @test(sake::guests filemapro::the_default_host_matches_windows)
pub fn follow_move(ctx: &mut Ctx<'_, '_, Kernel32>, from: &FoldedPath, to: Option<&FoldedPath>) {
    let dll = ctx.dll_mut();
    for section in dll.mappings.sections.values_mut() {
        relink(&mut section.file, from, to);
    }
    for read in dll.section_reads.values_mut() {
        relink(&mut read.path, from, to);
    }
}

/// `from` のファイルを `to` へ移した (`None` なら消した) 後の、写像の裏の道筋 `file` を直す。
///
/// # 契約
/// - 後: `from` は `to` に、`from` と違う `to` は `None` (置き換わった) になり、他は変わらない @test(sake::guests filemapro::the_default_host_matches_windows)
fn relink(file: &mut Option<FoldedPath>, from: &FoldedPath, to: Option<&FoldedPath>) {
    if file.as_ref() == Some(from) {
        *file = to.cloned();
    } else if file.as_ref() == to {
        *file = None;
    }
}
