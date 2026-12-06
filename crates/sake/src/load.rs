//! 配置: 解析したイメージをプロセスのアドレス空間へ置き、再配置と import の解決を行う。
//!
//! イメージの内容は一つの実体に置き、ページの権限が同じ並びごとにマッピングする。内容を
//! 見せないページは予約だけにする。

use std::collections::BTreeSet;

use kome::{Access, BackingOffset, MapSource, PageSize, ProcessId, Prot};

use crate::copies::shared;

use crate::end::{Broken, End, Unsupported};
use crate::guest::{GRANULE, PAGE, Va, host_len};
use crate::pe::{Image, Import};
use crate::win::{Env, USER_FIRST, USER_LAST};

/// # 契約
/// - 前: なし
/// - 後: 内部の状態の誤り `what` で実行を止める `End`
fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

/// イメージを置く基底を選ぶ。望む基底が空いていればそこへ、空いていなければ再配置できる
/// ときに限り、利用者の領域で最も低い空きへ置く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 望む基底が使えず再配置もできなければ `Unsupported::FixedBase`、空きが無ければ `Limit(Mappings)`、kome の失敗はそのまま
/// - 後: 望む基底が利用者の領域の粒度の境で空いていればそれ、そうでなければ利用者の領域で最も低い空き
/// - 失敗: 何も変えない
fn choose_base(env: &Env<'_>, process: ProcessId, image: &Image) -> Result<u32, End> {
    let size = image.size();
    let preferred = image.preferred_base;
    let fits = preferred >= USER_FIRST
        && preferred.is_multiple_of(GRANULE)
        && preferred.checked_add(size).is_some_and(|end| end.wrapping_sub(1) <= USER_LAST);
    if fits {
        let range = Va::new(preferred).range(u64::from(size)).ok_or(state("長さ 0 のイメージ"))?;
        let free = !env.kernel.next_mapping(process, range.start())?.is_some_and(|mapping| mapping.range().overlaps(range));
        if free {
            return Ok(preferred);
        }
    }
    if !image.relocatable {
        return Err(End::Unsupported(Unsupported::FixedBase(preferred)));
    }
    let within = Va::new(USER_FIRST).range(u64::from(USER_LAST.wrapping_sub(USER_FIRST)).saturating_add(1)).ok_or(state("利用者の範囲"))?;
    let granule = PageSize::new(u64::from(GRANULE)).ok_or(state("確保の粒度"))?;
    let found = env.kernel.find_free(process, u64::from(size), granule, within)?.ok_or(End::Limit(kome::Resource::Mappings))?;
    u32::try_from(found.get()).map_err(|_| state("32 ビットに収まらないアドレス"))
}

/// 内容の `at` にある 32 ビットへ `f` を施す。
///
/// # 契約
/// - 前: なし
/// - 拒む: `at` から 4 バイトが内容の外なら内部の状態の誤り
/// - 後: 内容の `at` の 32 ビット (リトルエンディアン) を `f` の値にする
/// - 変える: contents
/// - 失敗: 何も変えない
fn patch(contents: &mut [u8], at: u32, f: impl FnOnce(u32) -> u32) -> Result<(), End> {
    let start = host_len(at);
    let word = contents.get_mut(start..start.saturating_add(4)).ok_or(state("イメージの外の場所"))?;
    let bytes: [u8; 4] = (&*word).try_into().map_err(|_| state("4 バイトでない場所"))?;
    word.copy_from_slice(&f(u32::from_le_bytes(bytes)).to_le_bytes());
    Ok(())
}

/// 置いたイメージ。
pub struct Placed {
    /// 選んだ基底。
    pub base: Va,
    /// 書き込める節のうち、置くときに再配置か import の束ねで書き換えたページの先頭 (昇順)。
    pub patched: Vec<u32>,
}

/// ページの置き方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placing {
    /// 内容を見せない (予約だけ)。
    Reserved,
    /// その権限でそのまま見せる。
    Plain(Prot),
    /// 書くまでの写し (Windows の PAGE_WRITECOPY)。値は書いた後の権限。
    Copy(Prot),
}

/// イメージを `process` へ置き、基底と書き換えた書き込めるページを返す。`bind` は import ごとに境界の
/// 入口のアドレスを返す。イメージを受け取り、内容をその場で書き換えて実体へ写す (内容を複製しない)。
/// 書き込める節のページは、置くときに書き換えたものを除いて書くまでの写しにする ([`crate::copies`])。
///
/// # 契約
/// - 前: `image` は読んだ PE のイメージ @caller
/// - 拒む: 置けない (基底を選べない、`bind` が失敗する、場所がイメージの外、実体を作れない・覚えられない、写せない) なら `End`
/// - 後: 選んだ基底へ再配置と import の束ねを施した内容を、ページの置き方の並びごとに写して置き、基底と、書き換えた書き込めるページを返す。書き込める節の他のページは書くまでの写し。以後は写したマッピングだけが実体を生かす @test(sake::image image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows) @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 実体を作ってから一部のページを写した後で止まりうる。止めた実行は再開しない @test(any_damaged_library_keeps_the_runtime_whole)
/// - 順序: 再配置、import の束ね、実体への写し、ページの写し、実体の手放しの順 @test(sake::image image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
pub fn place(
    env: &mut Env<'_>,
    process: ProcessId,
    image: Image,
    mut bind: impl FnMut(&Import) -> Result<u32, End>,
) -> Result<Placed, End> {
    let base = choose_base(env, process, &image)?;
    let size = image.size();
    let Image { mut contents, pages, relocations, imports, .. } = image;
    let delta = base.wrapping_sub(image.preferred_base);
    let mut touched = BTreeSet::new();
    if delta != 0 {
        for &at in &relocations {
            patch(&mut contents, at, |value| value.wrapping_add(delta))?;
            touch(&mut touched, at);
        }
    }
    for import in &imports {
        let target = bind(import)?;
        patch(&mut contents, import.slot, |_| target)?;
        touch(&mut touched, import.slot);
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

    let mut placings = Vec::with_capacity(pages.len());
    let mut patched = Vec::new();
    for (index, prot) in pages.iter().enumerate() {
        let placing = match *prot {
            None => Placing::Reserved,
            Some(prot) if !prot.allows(Access::Write) => Placing::Plain(prot),
            Some(prot) if touched.contains(&index) => {
                patched.push(page_at(base, index)?);
                Placing::Plain(prot)
            }
            Some(prot) => Placing::Copy(prot),
        };
        placings.push(placing);
    }
    // 置き方が同じページの並びごとに置く。
    let mut first = 0usize;
    while let Some(&placing) = placings.get(first) {
        let mut count = 0usize;
        while placings.get(first.saturating_add(count)) == Some(&placing) {
            count = count.saturating_add(1);
        }
        let offset = u32::try_from(first).ok().and_then(|page| page.checked_mul(PAGE)).ok_or(state("ページの位置"))?;
        let len = u32::try_from(count).ok().and_then(|pages| pages.checked_mul(PAGE)).ok_or(state("ページの数"))?;
        let range = Va::new(base).checked_add(offset).and_then(|at| at.range(u64::from(len))).ok_or(state("ページの範囲"))?;
        let shown = MapSource::Backing { backing, offset: BackingOffset::new(u64::from(offset)) };
        match placing {
            Placing::Reserved => env.map(process, range, MapSource::Reserved, Prot::NONE)?,
            Placing::Plain(prot) => env.map(process, range, shown, prot)?,
            Placing::Copy(prot) => {
                let mapped = env.map(process, range, shown, shared(prot))?;
                for index in first..first.saturating_add(count) {
                    env.defer_copy(process, page_at(base, index)?, prot);
                }
                mapped
            }
        };
        first = first.saturating_add(count);
    }
    // 以後はマッピングだけが実体を生かす。
    env.kernel.release_backing(process, backing)?;
    Ok(Placed { base: Va::new(base), patched })
}

/// 内容の `at` から 4 バイトにかかるページの番号を `touched` に入れる。
///
/// # 契約
/// - 前: なし
/// - 後: `at` と `at + 3` のページの番号が `touched` にある
/// - 変える: touched
fn touch(touched: &mut BTreeSet<usize>, at: u32) {
    for byte in [at, at.saturating_add(3)] {
        if let Ok(index) = usize::try_from(byte / PAGE) {
            touched.insert(index);
        }
    }
}

/// 基底 `base` のイメージの `index` 番目のページの先頭。
///
/// # 契約
/// - 前: なし
/// - 拒む: 32 ビットに収まらなければ内部の状態の誤り
/// - 後: `base + index * PAGE`
fn page_at(base: u32, index: usize) -> Result<u32, End> {
    u32::try_from(index).ok().and_then(|index| index.checked_mul(PAGE)).and_then(|offset| base.checked_add(offset)).ok_or(state("ページの位置"))
}
