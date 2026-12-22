//! WebBrowser の部品 (guest/crt/sakeweb.c) が、ランタイムの側へ HTML と場所を任せる知らせ。実物の実行ファイルを動かす。

use sake::end::End;
use sake::host::page::{Page, PagePlace, PageView};
use sake::run::{Options, Program, Reference, run_program};
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::{WEBHOST, WEBLEFT};

/// ゲスト (guest/website.h) が流れに書く文書。文字列の終わりの NUL も流れの中身に入る。
const HTML: &str = "\u{FEFF}<style>body{font-family:\"Arial\";font-size:12;}</style><html><head><meta http-equiv=\"content-type\" \
content=\"text/html; charset=utf-8\"></head>選択したフォルダに「いたずら体験版2」フォルダが作成され、その中に解凍されます\r\n</html>\0";

/// `exe` を終わりまで動かして、受けた部品の変化を返す。
fn pages(exe: &'static [u8]) -> Vec<Page> {
    let mut host = FakeHost::new(Behavior::default());
    let outcome = run_program(&mut host, &mut Reference, Program::exe(exe), Options::default());
    assert_eq!(outcome.end, End::Exited { code: 42, exception: None });
    host.pages()
}

/// 部品は、開いたとき・大きさを持ったとき・文書を渡したとき・祖先と一緒に動いたとき・消えたときに一度ずつ知らせる。閉じずに終わったプロセスの部品も閉じる。
#[test]
fn the_page_follows_its_window() {
    // 親の枠は左 8・上 31 (guest/childnest.golden の parent と同じ様式) で、子はその中の (32, 14)。部品は大きさ 0 で作られ、埋め込まれて子の大きさになる。
    let place = PagePlace { left: 100, top: 105, width: 461, height: 198, shown: false };
    let moved = PagePlace { left: place.left + 50, top: place.top + 30, ..place };
    for (exe, after) in [(WEBHOST, None), (WEBLEFT, Some(moved))] {
        let seen = pages(exe);
        let Some(Page::Open { view, .. }) = seen.first() else { panic!("{seen:?}") };
        let view = PageView(view.0);
        let mut expected = vec![Page::Open { view, place: PagePlace { width: 0, height: 0, ..place } }, Page::Place { view, place }];
        let loads: Vec<_> = seen.iter().filter_map(|page| if let Page::Load { at, .. } = page { Some(*at) } else { None }).collect();
        let [at] = loads[..] else { panic!("{seen:?}") };
        expected.push(Page::Load { view, at, html: HTML.as_bytes().to_vec() });
        expected.extend(after.map(|place| Page::Place { view, place }));
        expected.push(Page::Close { view });
        assert_eq!(seen, expected);
    }
}
