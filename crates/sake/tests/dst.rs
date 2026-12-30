//! 決定的シミュレーション試験: ゲストを、種で決めた世界 (時計、転送の遅れと分け方、実行の区切り、失敗、資源の上限、保存して開き直す所)
//! で動かし、panic しないこと、同じ世界なら同じ実行になること、保存を挟んでも変わらないこと、ファイルを閉じることを確かめる
//! (docs/dst.md)。golden のあるゲストは何もしなくても毎朝 `dst_all.rs` が確かめる。PR でも確かめる状態の多いゲストを
//! `subjects!` に書く。

use std::time::{Duration, Instant};

use sake_dst_windows::{Subject, explore};

#[path = "common/machine_fonts.rs"]
mod machine_fonts;

/// PR で確かめる種の数。毎朝の CI は環境変数 `SAKE_DST_SEEDS` で増やす。
const SEEDS: u64 = 6;

/// 一つの試験が種を増やすのをやめる秒数。環境変数 `SAKE_DST_SECONDS` (毎朝の CI)。無ければ種の数だけで決まる。
fn budget() -> Result<Option<Duration>, String> {
    match std::env::var("SAKE_DST_SECONDS") {
        Ok(text) => text.parse().map(|seconds| Some(Duration::from_secs(seconds))).map_err(|error| format!("SAKE_DST_SECONDS={text}: {error}")),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("SAKE_DST_SECONDS: {error}")),
    }
}

/// `subject` を種の順に、秒数の上限まで調べる。重いゲストは一つの世界に何秒もかかるので、種の数だけでは毎朝の CI に収まらない。
fn explores(name: &str, subject: &Subject<'_>) -> Result<(), String> {
    let (seeds, budget, began) = (sake_dst::seeds(SEEDS)?, budget()?, Instant::now());
    for seed in seeds {
        explore::<sake_windows::All>(subject, seed..seed.saturating_add(1)).map_err(|failure| format!("{name} (SAKE_DST_SEED={} で再現): {failure}", failure.seed))?;
        if budget.is_some_and(|budget| began.elapsed() >= budget) {
            println!("{name}: 種 {seed} まで");
            break;
        }
    }
    Ok(())
}

/// `guest/<name>.c` のゲストを調べる。`files` は初めから記憶域に置くファイル。
fn holds(name: &str, files: &[(&str, &[u8])]) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{name} が guest/guests.toml に無い"))?;
    explores(name, &Subject { files, ..Subject::new(guest.exe) })
}

/// 機械のフォントを渡して、`guest/<name>.c` のゲストを調べる。
fn holds_with_fonts(name: &str) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{name} が guest/guests.toml に無い"))?;
    machine_fonts::with_machine_fonts(|fonts| explores(name, &Subject::new(sake::run::Program::exe(guest.exe).with_fonts(fonts))))
}

/// 機械のフォントを読むゲストごとに一つの試験にする。
macro_rules! font_subjects {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_eq!(holds_with_fonts(stringify!($name)), Ok(()));
            }
        )*
    };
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
subjects!(fiber, filemap, fls, flsorder, guard, heap, kernelrandom, othermem, pool, process, semaphore, signalwait, sleepex, srwlock, suspend, syncex, threadname, timerapc, tls, vquery, vwalk, waitaddr, waitmany, waittimer, tpio, tpioedge, hookown, termthread, procmisc, thrlocale, procw, heaplock, procmem);

// shell32: 道筋から作った項目と、ウィンドウのプロパティの保管所は、保存と実行の区切りを挟んでも変わらない。
subjects!(shellitem, winprops);

// wininet: InternetCrackUrl の入れ物は、保存と実行の区切りを挟んでも使える。
subjects!(crackurl2);

// Direct3D 9: テクスチャ・問い合わせ・交換の列の状態は、保存と実行の区切りを挟んでも変わらない。
subjects!(d3d8reset, d3d9chain, d3d9cube, d3d9own, d3d9query, d3d9random, d3d9reset, d3d9tex, d3d9volume);

// Direct3D 11 と DXGI: 文脈の口に付いた物と、資源の共有と交換の列。
subjects!(d3d11swap, d3d11use, dxgilegacy, dxgiwork);

// GDI: 選んだまま消したものは、保存と実行の区切りを挟んでも、選んでいる DC が無くなるまで残る。
subjects!(gdirandom);

// GDI+: 絵・ストリーム・ファイルから読んだ絵・画素を貸した状態は、保存と実行の区切りを挟んでも変わらない。
subjects!(gdipbuf, gdipfile, gdiplay, gdipload, gdiplock, gdipshare, gdipstart);

// DirectWrite: 形式・レイアウト・フォントの集まり・書体の状態と参照の数は、保存と実行の区切りと失敗を挟んでも変わらない。
font_subjects!(dwformat, dwhold, dwcollect, dwtypo, dwlayobj, dwinline, dwdraw, dwfall);

// 窓: 前面・入力の先・重なりの順・子と持ち主の関係・メッセージの列・カーソルと取り込み。
subjects!(window, msgstate, wintree, dialog, menu, zorder, showhide, activate, childwin, ownedwin, dlgfocus, capture, cursor, clipboard, scrollbars, editchild);

// 入力と音と時間: DirectInput の緩衝と取得、XInput、タイマー、DirectSound と XAudio2 の呼び返し、MCI と DirectShow、mmio。
subjects!(dinputnotify, dinputdata, dinputfg, dinputscan, xinput, xinputoff, joystick, mmtimer, timerorder, timershare, dsoundrandom, dsoundord, xaudiocb, xaudiosleep, xaudiotail, mciwave, mcistop, graphevent, graphmidi, mmiofile, mmiofail, acmstream);

// DirectDraw と古い Direct3D: 面の作成・付け外し・解放の順と、ゲストのメモリの確保。
subjects!(ddrandom, ddrefs, ddflip, ddclip, d3d1exec, d3d6vb);

// Direct2D: 描画先・装置・資源の状態。
subjects!(d2dtarget, d2ddevice, d2dchain, d2dpaint, d2dbitmap, d2dwic, d2dbrush, d2dswitch, d2dcontext);
font_subjects!(d2dlayout, d2dtext, d2dtextbig, d2dgradtext, d2dgdilayout, d2dstateparams, d2doblique, d2dbold, d2dmodes);

// WIC: ゲストの COM を呼び返して途中の状態を持つもの。
subjects!(wiconload, wicincoming, wicstreamjpg, wicjpgload, wicjpgshort, wicstreambmp, wicloadmeta, wicguest, wicguestfail, wicguestconv, wicguestconvfail, wicguestscale, wicguestcut, wiclazy, wicview, wicstack, wicturned);

// OpenGL: 表示リスト、文脈と共有、頂点配列の番地、名前、状態の積み重ね、GLU の物。
subjects!(gllist, glshare, wglctx, glarray, gltexname, glstate, glrandom, gluimage, gluquad);

// COM と暗号: 参照の数と状態を持つもの。
subjects!(comgraph, memstream, olestream, oleinit, comlast, errinfo, bstrmore, variant, clsidole, cryptrc4, cryptgen, bcryptsign);

#[test]
fn headless() {
    assert_eq!(holds("headless", &[("data.txt", sake_testkit::HEADLESS_DATA)]), Ok(()));
}
