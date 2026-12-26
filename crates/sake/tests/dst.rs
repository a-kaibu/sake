//! 決定的シミュレーション試験: ゲストを、種で決めた世界 (時計、転送の遅れと分け方、実行の区切り、失敗、資源の上限、保存して開き直す所)
//! で動かし、panic しないこと、同じ世界なら同じ実行になること、保存を挟んでも変わらないこと、ファイルを閉じることを確かめる
//! (docs/dst.md)。ゲストを足すには、`subjects!` に名前を一つ書く。

use std::ops::Range;

use sake_dst::{Subject, explore};

/// PR で確かめる種の数。毎朝の CI は環境変数 `SAKE_DST_SEEDS` で増やす。
const SEEDS: u64 = 6;

/// 環境変数 `name` の数 (無ければ `None`)。
fn number(name: &str) -> Result<Option<u64>, String> {
    match std::env::var(name) {
        Ok(text) => text.parse().map(Some).map_err(|error| format!("{name}={text}: {error}")),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("{name}: {error}")),
    }
}

/// 確かめる種。環境変数 `SAKE_DST_SEED` があればその種だけ (再現)。
fn seeds() -> Result<Range<u64>, String> {
    Ok(match number("SAKE_DST_SEED")? {
        Some(seed) => seed..seed.saturating_add(1),
        None => 0..number("SAKE_DST_SEEDS")?.unwrap_or(SEEDS),
    })
}

/// `guest/<name>.c` のゲストを調べる。`files` は初めから記憶域に置くファイル。
fn holds(name: &str, files: &[(&str, &[u8])]) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{name} が guest/guests.toml に無い"))?;
    let subject = Subject { files, ..Subject::new(guest.exe) };
    explore::<sake_windows::All>(&subject, seeds()?).map_err(|failure| format!("{name} (SAKE_DST_SEED={} で再現): {failure}", failure.seed))
}

/// ゲストごとに一つの試験にする (並べて走らせ、落ちたゲストだけを走らせ直す)。
macro_rules! subjects {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_eq!(holds(stringify!($name), &[]), Ok(()));
            }
        )*
    };
}

subjects!(apcwait, asyncio, critsec, d3d12dev, d3d12given, d3dfiles, d3dpreinc, d3dreflect, fileinfo, filelock, iocp, mutex, overlap, pipe, threadexit);

// kernel32 のハンドル・待ち・スレッドの覚え・メモリの記録は、保存と実行の区切りを挟んでも変わらない。
subjects!(fiber, filemap, fls, flsorder, guard, heap, kernelrandom, othermem, pool, process, semaphore, signalwait, sleepex, srwlock, suspend, syncex, threadname, timerapc, tls, vquery, vwalk, waitaddr, waitmany, waittimer);

// Direct3D 9: テクスチャ・問い合わせ・交換の列の状態は、保存と実行の区切りを挟んでも変わらない。
subjects!(d3d8reset, d3d9chain, d3d9cube, d3d9own, d3d9query, d3d9random, d3d9reset, d3d9tex, d3d9volume);

// Direct3D 11 と DXGI: 文脈の口に付いた物と、資源の共有と交換の列。
subjects!(d3d11swap, d3d11use, dxgilegacy, dxgiwork);

// GDI: 選んだまま消したものは、保存と実行の区切りを挟んでも、選んでいる DC が無くなるまで残る。
subjects!(gdirandom);

// GDI+: 絵・ストリーム・ファイルから読んだ絵・画素を貸した状態は、保存と実行の区切りを挟んでも変わらない。
subjects!(gdipbuf, gdipfile, gdiplay, gdipload, gdiplock, gdipshare, gdipstart);

#[test]
fn headless() {
    assert_eq!(holds("headless", &[("data.txt", sake_testkit::HEADLESS_DATA)]), Ok(()));
}
