//! 配置: 解析したイメージをプロセスのアドレス空間へ置き、再配置と import の解決を行う。
//!
//! イメージの内容は一つの実体に置き、ページの権限が同じ並びごとにマッピングする。内容を
//! 見せないページは予約だけにする。

use sake_kernel32_core::memory::regions::{Region, Wide};
use kome::{BackingOffset, MapSource, PageSize, ProcessId, Prot};

use sake_num::{Absent, OrAbsent as _};
use crate::end::{Broken, End, Unsupported};
use crate::copies::{Loaded, Patch, Run, run_from, touch, unwritten};
use crate::guest::{GRANULE, Va, host_len};

use crate::pe::{Image, Import, Width};
use crate::win::{Env, USER_FIRST, USER_LAST};

/// 利用者の範囲の終わり (含まない)。
const USER_END: u32 = USER_LAST + 1;

/// 内部の状態の誤り `what` で実行を止める `End`。
const fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

/// イメージを置く基底を選ぶ。望む基底が空いていればそこへ、空いていなければ再配置できる
/// ときに限り、利用者の領域で最も低い空きへ置く。
pub(crate) fn choose_base<A: Width>(env: &Env<'_>, process: ProcessId, image: &Image<A>) -> Result<u32, End> {
    let size = image.size();
    let wanted = image.preferred_base.wide();
    let fits = |preferred: &u32| {
        *preferred >= USER_FIRST
            && preferred.is_multiple_of(GRANULE)
            && Region { base: *preferred, len: size }.end().is_some_and(|end| end <= USER_END)
    };
    if let Some(preferred) = u32::try_from(wanted).ok().filter(fits) {
        let range = Va::new(preferred).range(u64::from(size)).ok_or(state("長さ 0 のイメージ"))?;
        let free = !env.kernel.next_mapping(process, range.start())?.is_some_and(|mapping| mapping.range().overlaps(range));
        if free {
            return Ok(preferred);
        }
    }
    if !image.relocatable {
        return Err(End::Unsupported(Unsupported::FixedBase(wanted)));
    }
    let within = Va::new(USER_FIRST).range(u64::from(USER_LAST.wrapping_sub(USER_FIRST)).saturating_add(1)).ok_or(state("利用者の範囲"))?;
    let granule = PageSize::new(u64::from(GRANULE)).ok_or(state("確保の粒度"))?;
    let found = env.kernel.find_free(process, u64::from(size), granule, within)?.ok_or(End::Limit(kome::Resource::Mappings))?;
    u32::try_from(found.get()).map_err(|_| state("32 ビットに収まらないアドレス"))
}

/// 内容の `at` にある幅 `bytes` の番地へ `f` を施す。
#[flux_rs::spec(fn<F>(&mut [u8], (u32, u32), F) -> Result<(), End>)]
fn patch<F: FnOnce(u64) -> u64>(contents: &mut [u8], (at, bytes): (u32, u32), f: F) -> Result<(), End> {
    let (start, len) = (host_len(at), host_len(bytes));
    let mut value = [0; 8];
    if len > value.len() {
        return Err(state("番地の幅"));
    }
    let place = contents.get_mut(start..).and_then(|tail| tail.get_mut(..len)).ok_or(state("イメージの外の場所"))?;
    value.iter_mut().zip(place.iter()).for_each(|(to, from)| *to = *from);
    place.iter_mut().zip(f(u64::from_le_bytes(value)).to_le_bytes()).for_each(|(to, from)| *to = from);
    Ok(())
}

/// 置いたイメージ。
pub struct Placed {
    /// 選んだ基底。
    pub base: Va,
    /// DYNAMIC_BASE の印の無いイメージの書き込める節のうち、置くときに再配置で書き換えたページの先頭 (昇順)。import の表へ書いたページは含まない
    /// (Windows は私有の PAGE_READWRITE と答える。guest/imgiat.golden)。
    pub patched: Vec<u32>,
}

/// イメージを `process` へ置き、基底と書き換えた書き込めるページを返す。`bind` は import ごとに境界の
/// 入口のアドレスを返す。イメージを受け取り、内容をその場で書き換えて実体へ写す (内容を複製しない)。
/// 置いたページは、置くときに書き換えたものを除いて書くまでの写しにする ([`crate::copies`])。
///
/// # 契約
/// - 前: `image` は読んだ PE のイメージ @caller
/// - 拒む: 置けない (基底を選べない、`bind` が失敗する、場所がイメージの外、実体を作れない・覚えられない、写せない) なら `End`
/// - 後: 選んだ基底へ再配置と import の束ねを施した内容を、ページの置き方の並びごとに写して置き、基底と、書き換えた書き込めるページを返す。書き換えていない他の置いたページは書くまでの写し。以後は写したマッピングだけが実体を生かす @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows) @test(sake::guests imgwrite::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 実体を作ってから一部のページを写した後で止まりうる。止めた実行は再開しない @test(any_damaged_library_keeps_the_runtime_whole)
/// - 順序: 再配置、import の束ね、実体への写し、ページの写し、実体の手放しの順 @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
#[flux_rs::spec(fn<A, F>(&mut Env, &crate::win::kernel32::vm::Recording, ProcessId, Image<A>, F) -> Result<Placed, End>)]
pub(crate) fn place<A: Width, F: FnMut(&Import) -> Result<u32, End>>(
    env: &mut Env<'_>,
    recording: &crate::win::kernel32::vm::Recording,
    process: ProcessId,
    image: Image<A>,
    mut bind: F,
) -> Result<Placed, End> {
    let base = choose_base(env, process, &image)?;
    let size = image.size();
    let Image { mut contents, pages, relocations, low_relocations, imports, .. } = image;
    let delta = Wide { base: u64::from(base), offset: image.preferred_base.wide() }.back();
    // 置いたページは全て書くまでの写し (Windows は後から VirtualProtect で書ける権限にしたページも、書くまで
    // 写しと見せる。guest/vprotimg.golden の text.rwx・header.rw)。置くときに書き換えたページは写しから外し、
    // 再配置で書き換えた書き込める節のページを覚える。DYNAMIC_BASE の印のあるイメージの再配置は、Windows では写しのもとの側で
    // 済んでいて、書き換えたページも書くまでの写しのまま (guest/vwalk.golden の moved)。
    let mut copies = unwritten(&pages);
    let mut patched = Vec::new();
    if delta != 0 {
        for (places, bytes) in [(&relocations, A::BYTES), (&low_relocations, u32::BYTES)] {
            for &at in places {
                crate::pe::add_at(&mut contents, crate::pe::Slot { at, bytes }, delta).ok_or(state("イメージの外の場所"))?;
                if !image.dynamic_base {
                    touch(&mut copies, &mut patched, Loaded { base, pages: &pages }, Patch { at, bytes });
                }
            }
        }
    }
    // import の表へ書いたページも写しから外す。Windows はそのページを私有の PAGE_READWRITE と答える (guest/imgiat.golden)
    // ので、VirtualQuery が断る `patched` (再配置で書き換えたページ) には足さない。
    let mut bound = Vec::new();
    for import in &imports {
        let target = bind(import)?;
        patch(&mut contents, (import.slot, A::BYTES), |_| u64::from(target))?;
        touch(&mut copies, &mut bound, Loaded { base, pages: &pages }, Patch { at: import.slot, bytes: A::BYTES });
    }

    let backing = env.kernel.create_backing(process, u64::from(size))?;
    match env.fill(backing, u64::from(size), &contents) {
        Ok(true) => {}
        Ok(false) => return Err(state("作った実体が無い")),
        Err(_) => {
            env.kernel.release_backing(process, backing)?;
            return Err(End::Limit(kome::Resource::HostMemory));
        }
    }

    map_pages(env, recording, process, Pages { base, backing, pages: &pages }, copies)?;
    // 以後はマッピングだけが実体を生かす。
    env.kernel.release_backing(process, backing)?;
    Ok(Placed { base: Va::new(base), patched })
}

/// `base` に置く、実体 `backing` の中身とページの権限。
pub(crate) struct Pages<'a> {
    /// 先頭。
    pub base: u32,
    /// 中身の実体 (先頭から)。
    pub backing: kome::BackingId,
    /// ページごとの権限。`None` のページは予約だけ。
    pub pages: &'a [Option<Prot>],
}

/// 権限が同じページの並びごとに置き、立ったビットの `copies` のページを書くまでの写しにする。
///
/// # Errors
/// 写せない。
pub(crate) fn map_pages(env: &mut Env<'_>, recording: &crate::win::kernel32::vm::Recording, process: ProcessId, Pages { base, backing, pages }: Pages<'_>, copies: Vec<u64>) -> Result<(), End> {
    // 権限が同じページの並びごとに置く。
    let mut first = 0usize;
    while first < pages.len() {
        let Run { prot, offset, len, next } = run_from(&pages, first).ok_or(state("ページの表"))?;
        let range = Region { base, len: offset }.end().map(Va::new).and_then(|at| at.range(u64::from(len))).ok_or(state("ページの範囲"))?;
        let source = match prot {
            Some(_) => MapSource::Backing { backing, offset: BackingOffset::new(u64::from(offset)) },
            None => MapSource::Reserved,
        };
        env.map(recording, process, range, source, prot.absent(Absent::Omitted, Prot::NONE))?;
        first = next;
    }
    env.defer_copies(process, backing, base, copies);
    Ok(())
}

/// 像の写像の中身。基底は同じファイルの前の像の基底 `known`、無ければ像を置ける所 (置き直せない像は望む基底)。
///
/// # Errors
/// 置ける所が無いか、再配置の場所が像の外。
pub fn section_image<A: Width>(env: &Env<'_>, process: ProcessId, image: Image<A>, known: Option<u32>) -> Result<(u32, Vec<u8>, Vec<Option<Prot>>), End> {
    let base = match known {
        Some(base) => base,
        None if !image.relocatable => u32::try_from(image.preferred_base.wide()).map_err(|_| state("32 ビットに収まらない望む基底"))?,
        None => choose_base(env, process, &image)?,
    };
    let (contents, pages) = crate::pe::rebased(image, base).ok_or(state("再配置の場所"))?;
    Ok((base, contents, pages))
}
