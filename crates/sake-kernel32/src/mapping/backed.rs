//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

use sake::end::End;
use sake::host::Transfer;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
pub use sake::win::kernel32::mapping::shell::{held, held_below};
pub use sake_winfiles::relocating::rules::USER_MAPPED_FILE;
use sake::win::kernel32::file::{whole_bytes, issue};
use sake::win::kernel32::mapping::backed::{Purpose, SectionRead};
use sake::win::kernel32::mapping::sections;
use sake::win::leaf::{Finished, called};
use sake::win::step::ended;
use sake::win::{Answered, state, Outgoing, Pending, Reply, Whole};
use sake_kernel32_core::mapping::create::{self, Load};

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
    let Load { len, asked, protect, name, image } = load;
    let purpose = if image { Purpose::Image } else { Purpose::Mapping };
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Read { file: token, offset: 0, len: asked }), Some(key))? else {
        return Err(unsupported(api, Kernel32Case::FileMappingOutOfResources));
    };
    ctx.dll_mut().section_reads.insert(io, SectionRead { purpose, api: called(crate::TABLES, api)?, path: Some(path), len, asked, protect, name, writes: Vec::new() });
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Section, answer: None }))
}

/// 写像の中身の読み込みが終端した。中身を実体に入れて写像を作り、答えを返す。ファイルはゲストのものなので閉じない。
///
/// # 契約
/// - 拒む: 覚えていない要求、読み込みの失敗か取消、実体を作れない、鍵かハンドルが尽きれば `End`
/// - 後: データファイルは [`crate::dynamic::datafile::placed`] の答え @test(sake::guests datafile::the_default_host_matches_windows)。他は中身と、読む間に同じファイルへ書いた内容を実体に入れ、新しい写像のハンドルと最後のエラー 0。読む間に同じ名前のオブジェクトができていればその答え @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みの記録を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Finished { io, file, outcome, data } = finished;
    let read = ctx.dll_mut().section_reads.remove(&io).ok_or(state("写像の無いファイルの読み込み"))?;
    {
        let (_, core, env) = ctx.parts();
        match read.purpose {
            Purpose::Mapping | Purpose::Image => core.files.end(file, 0, None, env.host),
            // データファイルのために開いたファイルは読み終えたら閉じる。
            Purpose::Datafile { .. } => core.files.finish_reading(file, u64::from(read.asked), env.host),
        }
    }
    let Some(bytes) = whole_bytes(outcome, u64::from(read.asked), data)? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingReadFailed));
    };
    if read.purpose == Purpose::Image {
        if !read.writes.is_empty() {
            return Err(unsupported(read.api.name, Kernel32Case::UnmeasuredImageMapping));
        }
        return super::image::placed(ctx, read.api.name, bytes, read.path);
    }
    // データファイルの資源は、写像に入れる中身から引く。
    let datafile = match read.purpose {
        Purpose::Mapping | Purpose::Image => None,
        Purpose::Datafile { exclusive } => Some((crate::dynamic::datafile::resources(read.api.name, bytes)?, exclusive)),
    };
    let load = Load { len: read.len, asked: read.asked, protect: read.protect, name: read.name, image: false };
    let written = std::iter::once((0, bytes)).chain(read.writes.iter().map(|(offset, data)| (*offset, data.bytes())));
    let (answer, made) = create::backed(sections(ctx), load, written).map_err(|halt| ended(read.api.name, halt))?;
    if let Some(key) = made {
        ctx.dll_mut().mappings.get_mut(key).ok_or(state("作った写像が無い"))?.file.clone_from(&read.path);
        if let Some((resources, exclusive)) = datafile {
            let path = read.path.ok_or(state("データファイルの道筋が無い"))?;
            return crate::dynamic::datafile::placed(ctx, read.api.name, (answer.value, key), (resources, path, exclusive, read.len));
        }
    }
    Ok(Answered { value: answer.value, error: answer.error.ok_or(state("写像の答えの最後のエラーが無い"))? })
}
