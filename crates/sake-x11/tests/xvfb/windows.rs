use super::*;
use super::pictures::ask_image;
use super::pixmaps::pixmap;

/// 背景の画素 (属性 1) を持つウィンドウと、その中の子、ウィンドウに描く xor の GC を作る。答えはそれぞれの番号。
fn built(talk: &mut Talk<'_>) -> [u32; 3] {
    let root = talk.root;
    let [window, child, ink] = [1, 2, 4].map(|number| talk.id(number));
    for (id, parent, x, width, height, pixel) in [(window, root, 10, 60, 40, 0x0020_4060), (child, window, 30, 20, 10, 0x00C0_8040)] {
        let request = talk.request(1, 24).u32(id).u32(parent).i16(x).i16(x).u16(width).u16(height).u16(0).u16(1).u32(0).u32(0x2).u32(pixel);
        talk.send(request);
    }
    let request = talk.request(55, 0).u32(ink).u32(window).u32(0x5).u32(6).u32(0x00FF_00FF);
    talk.send(request);
    [window, child, ink]
}

/// ウィンドウの全体を読み戻す。
fn whole(talk: &mut Talk<'_>, window: u32) {
    ask_image(talk, window, (0, 0), (60, 40), u32::MAX);
}

/// 要求を送って、ウィンドウの全体を読み戻す。
fn step(talk: &mut Talk<'_>, window: u32, request: Request) {
    talk.send(request);
    whole(talk, window);
}

/// ウィンドウの中ほどに xor の長方形を重ねて読み戻す。
fn inked(talk: &mut Talk<'_>, window: u32, ink: u32) {
    let request = talk.request(70, 0).u32(window).u32(ink).i16(5).i16(5).u16(40).u16(30);
    step(talk, window, request);
}

/// 地の色のウィンドウに描いて読み戻す。子、背景の塗り直し、pixmap からの写し、はみ出る読み。
fn shown(talk: &mut Talk<'_>) {
    let [window, child, ink] = built(talk);
    let stock = talk.id(3);
    // 出ていないウィンドウは読めない。
    whole(talk, window);
    for id in [window, child] {
        let request = talk.request(8, 0).u32(id);
        step(talk, window, request);
    }
    inked(talk, window, ink);
    // pixmap から写す。
    stocked(talk, ink, (16, 16));
    let request = talk.request(62, 0).u32(stock).u32(window).u32(ink).i16(0).i16(0).i16(20).i16(2).u16(30).u16(20);
    step(talk, window, request);
    ask_image(talk, window, (7, 3), (11, 13), 0x0000_FF00);
    let request = talk.request(61, 0).u32(window).i16(2).i16(2).u16(30).u16(0);
    step(talk, window, request);
    // 画像を置く (ZPixmap の 3×2 画素)。
    let pixels: Vec<u8> = (0..6_u32).flat_map(|pixel| 0x0012_3456_u32.wrapping_mul(pixel).to_le_bytes()).collect();
    let request = talk.request(72, 2).u32(window).u32(ink).u16(3).u16(2).i16(50).i16(30).u8(0).u8(24).u16(0).padded(&pixels);
    step(talk, window, request);
    // 子を外すと、下は親の背景で塗り直される。
    let request = talk.request(10, 0).u32(child);
    step(talk, window, request);
    // ウィンドウからはみ出る読み。
    for (x, width) in [(-1, 4), (58, 4)] {
        ask_image(talk, window, (x, 0), (width, 4), u32::MAX);
    }
}

#[test]
fn window_pixels_match_xvfb() {
    compare(Order::Little, shown);
    compare(Order::Big, shown);
}

/// ウィンドウに輪郭を描く。子がある間は切り抜きが幾つもの長方形になり、外せば一つになる。
fn outlined(talk: &mut Talk<'_>) {
    let [window, child, ink] = built(talk);
    mapped(talk, &[window, child]);
    for id in [None, Some(child)] {
        if let Some(id) = id {
            let request = talk.request(10, 0).u32(id);
            talk.send(request);
        }
        // 全て内側の形、下や右へはみ出る形、幅の無い形。
        for (left, top, width, height) in [(3_i16, 3_i16, 20_u16, 12_u16), (5, 25, 10, 30), (45, 5, 30, 10), (26, 2, 0, 0)] {
            let request = talk.request(67, 0).u32(window).u32(ink).i16(left).i16(top).u16(width).u16(height);
            step(talk, window, request);
        }
    }
}

#[test]
fn window_outlines_match_xvfb() {
    compare(Order::Little, outlined);
    compare(Order::Big, outlined);
}

/// ウィンドウと同じ大きさの pixmap (番号 3) を作り、左上から `size` を `ink` で塗る。
fn stocked(talk: &mut Talk<'_>, ink: u32, (width, height): (u16, u16)) {
    let root = talk.root;
    pixmap(talk, 3, 24, root, (60, 40));
    let request = talk.request(70, 0).u32(talk.id(3)).u32(ink).i16(0).i16(0).u16(width).u16(height);
    talk.send(request);
}

/// ウィンドウを順に出す。
fn mapped(talk: &mut Talk<'_>, windows: &[u32]) {
    for &window in windows {
        let request = talk.request(8, 0).u32(window);
        talk.send(request);
    }
}

/// `CopyArea` の写し元・写し先・GC。
struct Copy {
    source: u32,
    destination: u32,
    context: u32,
}

/// `CopyArea` の要求。
fn copied(talk: &Talk<'_>, copy: Copy, (from, to): ((i16, i16), (i16, i16)), (width, height): (u16, u16)) -> Request {
    talk.request(62, 0).u32(copy.source).u32(copy.destination).u32(copy.context).i16(from.0).i16(from.1).i16(to.0).i16(to.1).u16(width).u16(height)
}

/// ウィンドウから写す: 中の重なる写し (巻き上げ)、子に覆われた写し元、はみ出る写し元、pixmap への写し、`GraphicsExposure` を
/// 求めない GC、背景の無いウィンドウ。
fn scrolled(talk: &mut Talk<'_>) {
    let [window, child, ink] = built(talk);
    let [stock, quiet] = [3, 5].map(|number| talk.id(number));
    mapped(talk, &[window, child]);
    // GXcopy の GC (知らせない)。
    let request = talk.request(55, 0).u32(quiet).u32(window).u32(0x1_0000).u32(0);
    talk.send(request);
    // 写し元の pixmap を先に作って、ウィンドウに xor で重ねる長方形を描く。
    stocked(talk, ink, (60, 40));
    inked(talk, window, ink);
    // 上への巻き上げ、右下への写し、子の下から・ウィンドウの外からの写し。
    for (from, to, size) in [((0, 8), (0, 0), (60, 32)), ((2, 2), (9, 7), (30, 20)), ((25, 25), (2, 2), (30, 15)), ((-5, -5), (20, 20), (20, 20)), ((50, 30), (1, 1), (30, 30))] {
        let request = copied(talk, Copy { source: window, destination: window, context: ink }, (from, to), size);
        step(talk, window, request);
    }
    let request = copied(talk, Copy { source: window, destination: window, context: quiet }, ((25, 25), (5, 20)), (25, 15));
    step(talk, window, request);
    // pixmap へ。覆われた所は写し先に残る。
    let request = copied(talk, Copy { source: window, destination: stock, context: ink }, ((20, 20), (0, 0)), (45, 25));
    talk.send(request);
    ask_image(talk, stock, (0, 0), (60, 40), u32::MAX);
    // 外へはみ出る pixmap からの写しは、背景で塗る。
    let request = copied(talk, Copy { source: stock, destination: window, context: ink }, ((50, 30), (0, 0)), (20, 20));
    step(talk, window, request);
}

#[test]
fn copies_from_windows_match_xvfb() {
    compare(Order::Little, scrolled);
    compare(Order::Big, scrolled);
}
