/*
 * DirectDraw の縦断シナリオ (D2): VN のエンジンが使う形をなぞる。DirectDraw 7 を作り、ウィンドウの
 * 協調レベル (DDSCL_NORMAL)、主面とクリッパ、システムメモリのオフスクリーン面 (32 ビットと
 * 8 ビットの色表つき)、Lock と Unlock、塗りつぶしと転送 (Blt・BltFast、拡大、色のキー)、色表、
 * 面の喪失と復旧 (IsLost・Restore)、参照の数、使い方の誤りの答えを書く。
 *
 * 画素は Lock した面のメモリを直に読む (FNV-1a の要約と、決めた位置の生の値)。出力には、実行の
 * たびに変わる値 (アドレス、画面の大きさ) を含めない。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_IDirectDrawSurface7 = {0x06675a80, 0x3b9b, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_IDirectDraw = {0x6c14db80, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static DWORD fnv(DWORD value, const BYTE *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        value = (value ^ bytes[i]) * 16777619u;
    }
    return value;
}

static void desc(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    line(name, (DWORD)surface->vtbl->get_surface_desc(surface, &d));
    put(name);
    put(".flags=");
    put_hex(d.flags);
    put(" caps=");
    put_hex(d.caps.caps);
    put(" format=");
    put_hex(d.format.flags);
    put(",");
    put_hex(d.format.bit_count);
    put(",");
    put_hex(d.format.red_mask);
    put(",");
    put_hex(d.format.green_mask);
    put(",");
    put_hex(d.format.blue_mask);
    put(",");
    put_hex(d.format.alpha_mask);
    put("\r\n");
}

/* 面の大きさと行の幅と、画素の要約。 */
static void pixels(const char *name, SURFACE *surface, DWORD bytes_per_pixel) {
    DDSURFACEDESC2 d;
    DWORD y;
    DWORD sum = 2166136261u;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
    put(name);
    put(" lock=");
    put_hex((DWORD)hr);
    if (hr == DD_OK) {
        const BYTE *row = (const BYTE *)d.surface;
        put(" size=");
        put_hex(d.width);
        put(",");
        put_hex(d.height);
        put(" pitch=");
        put_hex((DWORD)d.pitch);
        put(" flags=");
        put_hex(d.flags);
        for (y = 0; y < d.height; y++) {
            sum = fnv(sum, row + (LONG)y * d.pitch, d.width * bytes_per_pixel);
        }
        put(" hash=");
        put_hex(sum);
        put(" first=");
        put_hex(bytes_per_pixel == 4 ? *(const DWORD *)row : row[0]);
        put(" unlock=");
        put_hex((DWORD)surface->vtbl->unlock(surface, NULL));
    }
    put("\r\n");
}

static SURFACE *offscreen(const char *name, DD *dd, DWORD width, DWORD height, DWORD bits) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = width;
    d.height = height;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.format.size = sizeof d.format;
    if (bits == 8) {
        d.format.flags = DDPF_RGB | DDPF_PALETTEINDEXED8;
        d.format.bit_count = 8;
    } else {
        d.format.flags = DDPF_RGB;
        d.format.bit_count = 32;
        d.format.red_mask = 0x00FF0000u;
        d.format.green_mask = 0x0000FF00u;
        d.format.blue_mask = 0x000000FFu;
    }
    line(name, (DWORD)dd->vtbl->create_surface(dd, &d, &surface, NULL));
    return surface;
}

/* 32 ビットの面に模様を書く (x と y から決まる色)。 */
static void pattern(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    DWORD x;
    DWORD y;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT | DDLOCK_WRITEONLY, NULL);
    line(name, (DWORD)hr);
    if (hr != DD_OK) {
        return;
    }
    for (y = 0; y < d.height; y++) {
        DWORD *row = (DWORD *)((BYTE *)d.surface + (LONG)y * d.pitch);
        for (x = 0; x < d.width; x++) {
            row[x] = (x * 4u) << 16 | (y * 5u) << 8 | ((x + y) & 0xFFu);
        }
    }
    line("pattern.unlock", (DWORD)surface->vtbl->unlock(surface, NULL));
}

static HRESULT fill(SURFACE *surface, LONG left, LONG top, LONG right, LONG bottom, DWORD color) {
    DDBLTFX fx;
    DDRECT rect;
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = color;
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    return surface->vtbl->blt(surface, &rect, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    DD *dd = NULL;
    DD *old = NULL;
    SURFACE *primary = NULL;
    SURFACE *image = NULL;
    SURFACE *copy = NULL;
    SURFACE *indexed = NULL;
    SURFACE *indexed_copy = NULL;
    SURFACE *again = NULL;
    CLIPPER *clipper = NULL;
    PALETTE *palette = NULL;
    PALETTE *got_palette = NULL;
    PALETTEENTRY entries[256];
    PALETTEENTRY read[4];
    DDSURFACEDESC2 d;
    DDRECT from;
    DDRECT to;
    DDCOLORKEY key;
    HWND got_hwnd = NULL;
    DWORD i;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddraw: start\r\n");

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDdraw";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDdraw", "ddraw", WS_POPUP, 100, 100, 160, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);

    /* 作る。別のインターフェイスを問い合わせる。 */
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    if (dd == NULL) {
        ExitProcess(1);
    }
    line("create.bad_iid", (DWORD)DirectDrawCreateEx(NULL, (void **)&old, &IID_IDirectDrawSurface7, NULL));
    line("query.old", (DWORD)dd->vtbl->query_interface(dd, &IID_IDirectDraw, (void **)&old));
    if (old != NULL) {
        line("query.old.release", ((DD *)old)->vtbl->release(old));
    }
    line("add_ref", dd->vtbl->add_ref(dd));
    line("release", dd->vtbl->release(dd));

    /* 協調レベルの前の面。 */
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    line("primary.before_level", (DWORD)dd->vtbl->create_surface(dd, &d, &primary, NULL));
    line("level.normal", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    line("primary", (DWORD)dd->vtbl->create_surface(dd, &d, &primary, NULL));
    desc("primary.desc", primary);
    line("primary.lost", (DWORD)primary->vtbl->is_lost(primary));
    line("primary.second", (DWORD)dd->vtbl->create_surface(dd, &d, &again, NULL));

    /* クリッパ。 */
    line("clipper", (DWORD)dd->vtbl->create_clipper(dd, 0, &clipper, NULL));
    line("clipper.hwnd.none", (DWORD)clipper->vtbl->get_hwnd(clipper, &got_hwnd));
    line("clipper.set_hwnd", (DWORD)clipper->vtbl->set_hwnd(clipper, 0, window));
    line("clipper.get_hwnd", (DWORD)clipper->vtbl->get_hwnd(clipper, &got_hwnd));
    line("clipper.same", got_hwnd == window);
    line("primary.set_clipper", (DWORD)primary->vtbl->set_clipper(primary, clipper));

    /* 32 ビットのオフスクリーン面。 */
    image = offscreen("image", dd, 64, 48, 32);
    desc("image.desc", image);
    pixels("image.new", image, 4);
    pattern("pattern.lock", image);
    pixels("image.pattern", image, 4);
    zero(&d, sizeof d);
    d.size = sizeof d;
    line("lock.first", (DWORD)image->vtbl->lock(image, NULL, &d, DDLOCK_WAIT, NULL));
    line("lock.twice", (DWORD)image->vtbl->lock(image, NULL, &d, DDLOCK_WAIT, NULL));
    line("unlock.first", (DWORD)image->vtbl->unlock(image, NULL));
    line("unlock.again", (DWORD)image->vtbl->unlock(image, NULL));
    from.left = 8;
    from.top = 4;
    from.right = 24;
    from.bottom = 12;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = image->vtbl->lock(image, &from, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
    line("lock.rect", (DWORD)hr);
    if (hr == DD_OK) {
        line("lock.rect.first", *(const DWORD *)d.surface);
        line("lock.rect.size", d.width << 16 | d.height);
        line("lock.rect.unlock", (DWORD)image->vtbl->unlock(image, &from));
    }

    /* 塗りつぶし。範囲の外の矩形。 */
    line("fill", (DWORD)fill(image, 4, 4, 20, 10, 0x00112233u));
    line("fill.outside", (DWORD)fill(image, 60, 40, 70, 50, 0x00445566u));
    line("fill.empty", (DWORD)fill(image, 10, 10, 10, 20, 0x00445566u));
    pixels("image.fill", image, 4);

    /* 行の幅が端数の面、画素の形式を指定しない面、ビデオメモリの面。 */
    {
        SURFACE *odd = offscreen("odd32", dd, 33, 5, 32);
        if (odd != NULL) {
            pixels("odd32.pixels", odd, 4);
            line("odd32.release", odd->vtbl->release(odd));
        }
        odd = offscreen("odd8", dd, 13, 3, 8);
        if (odd != NULL) {
            pixels("odd8.pixels", odd, 1);
            line("odd8.release", odd->vtbl->release(odd));
        }
        zero(&d, sizeof d);
        d.size = sizeof d;
        d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        d.width = 17;
        d.height = 3;
        d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
        odd = NULL;
        line("plain", (DWORD)dd->vtbl->create_surface(dd, &d, &odd, NULL));
        if (odd != NULL) {
            desc("plain.desc", odd);
            pixels("plain.pixels", odd, 4);
            line("plain.release", odd->vtbl->release(odd));
        }
        d.caps.caps = DDSCAPS_OFFSCREENPLAIN;
        odd = NULL;
        line("video", (DWORD)dd->vtbl->create_surface(dd, &d, &odd, NULL));
        if (odd != NULL) {
            desc("video.desc", odd);
            line("video.lost", (DWORD)odd->vtbl->is_lost(odd));
            line("video.release", odd->vtbl->release(odd));
        }
    }
    zero(&d, sizeof d);
    d.size = sizeof d;
    line("primary.size.desc", (DWORD)primary->vtbl->get_surface_desc(primary, &d));
    line("primary.size", d.width << 16 | d.height);
    line("primary.pitch", (DWORD)d.pitch);

    /* 転送: 同じ大きさ、拡大、BltFast、色のキー。 */
    copy = offscreen("copy", dd, 64, 48, 32);
    line("copy.fill", (DWORD)fill(copy, 0, 0, 64, 48, 0x00808080u));
    from.left = 0;
    from.top = 0;
    from.right = 16;
    from.bottom = 12;
    to.left = 2;
    to.top = 3;
    to.right = 18;
    to.bottom = 15;
    line("blt", (DWORD)copy->vtbl->blt(copy, &to, image, &from, DDBLT_WAIT, NULL));
    to.left = 20;
    to.top = 0;
    to.right = 52;
    to.bottom = 24;
    line("blt.stretch", (DWORD)copy->vtbl->blt(copy, &to, image, &from, DDBLT_WAIT, NULL));
    pixels("copy.blt", copy, 4);
    line("blt_fast", (DWORD)copy->vtbl->blt_fast(copy, 30, 30, image, &from, DDBLTFAST_NOCOLORKEY | DDBLTFAST_WAIT));
    line("blt_fast.outside", (DWORD)copy->vtbl->blt_fast(copy, 56, 40, image, &from, DDBLTFAST_NOCOLORKEY | DDBLTFAST_WAIT));
    key.low = 0x00112233u;
    key.high = 0x00112233u;
    line("color_key", (DWORD)image->vtbl->set_color_key(image, DDCKEY_SRCBLT, &key));
    key.low = 0;
    key.high = 0;
    line("color_key.get", (DWORD)image->vtbl->get_color_key(image, DDCKEY_SRCBLT, &key));
    line("color_key.low", key.low);
    from.left = 0;
    from.top = 0;
    from.right = 24;
    from.bottom = 12;
    line("blt_fast.key", (DWORD)copy->vtbl->blt_fast(copy, 0, 34, image, &from, DDBLTFAST_SRCCOLORKEY | DDBLTFAST_WAIT));
    pixels("copy.fast", copy, 4);

    /* 8 ビットの色表つきの面。 */
    for (i = 0; i < 256; i++) {
        entries[i].red = (BYTE)i;
        entries[i].green = (BYTE)(255 - i);
        entries[i].blue = (BYTE)(i * 3);
        entries[i].flags = 0;
    }
    line("palette", (DWORD)dd->vtbl->create_palette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, entries, &palette, NULL));
    indexed = offscreen("indexed", dd, 32, 16, 8);
    desc("indexed.desc", indexed);
    line("indexed.get_palette.none", (DWORD)indexed->vtbl->get_palette(indexed, &got_palette));
    line("indexed.set_palette", (DWORD)indexed->vtbl->set_palette(indexed, palette));
    line("indexed.get_palette", (DWORD)indexed->vtbl->get_palette(indexed, &got_palette));
    line("indexed.same_palette", got_palette == palette);
    if (got_palette != NULL) {
        line("indexed.got.release", got_palette->vtbl->release(got_palette));
    }
    line("palette.get", (DWORD)palette->vtbl->get_entries(palette, 0, 10, 4, read));
    line("palette.read", (DWORD)read[1].red | (DWORD)read[1].green << 8 | (DWORD)read[1].blue << 16);
    entries[0].red = 9;
    line("palette.set", (DWORD)palette->vtbl->set_entries(palette, 0, 0, 1, entries));
    line("indexed.fill", (DWORD)fill(indexed, 0, 0, 32, 16, 7));
    line("indexed.fill.part", (DWORD)fill(indexed, 4, 2, 12, 6, 200));
    pixels("indexed.pixels", indexed, 1);
    indexed_copy = offscreen("indexed.copy", dd, 32, 16, 8);
    line("indexed.blt", (DWORD)indexed_copy->vtbl->blt(indexed_copy, NULL, indexed, NULL, DDBLT_WAIT, NULL));
    pixels("indexed.copy.pixels", indexed_copy, 1);
    line("blt.cross_format", (DWORD)copy->vtbl->blt(copy, NULL, indexed, NULL, DDBLT_WAIT, NULL));

    /* 主面への転送 (クリッパの矩形へ)。 */
    to.left = 100;
    to.top = 100;
    to.right = 164;
    to.bottom = 148;
    line("primary.blt", (DWORD)primary->vtbl->blt(primary, &to, image, NULL, DDBLT_WAIT, NULL));

    /* 見えているウィンドウへの主面の転送。クライアントの (5, 5) は塗った色、(30, 20) は模様。 */
    {
        HDC dc;
        line("show", (DWORD)ShowWindow(window, SW_SHOW));
        line("shown.blt", (DWORD)primary->vtbl->blt(primary, &to, image, NULL, DDBLT_WAIT, NULL));
        dc = GetDC(window);
        line("shown.fill", GetPixel(dc, 5, 5));
        line("shown.pattern", GetPixel(dc, 30, 20));
        line("shown.release_dc", (DWORD)ReleaseDC(window, dc));
    }

    /* 喪失と復旧。システムメモリの面は失われない。 */
    line("image.lost", (DWORD)image->vtbl->is_lost(image));
    line("image.restore", (DWORD)image->vtbl->restore(image));
    line("restore_all", (DWORD)dd->vtbl->restore_all_surfaces(dd));
    line("test_level", (DWORD)dd->vtbl->test_cooperative_level(dd));

    /* 参照の数。 */
    line("indexed_copy.release", indexed_copy->vtbl->release(indexed_copy));
    line("indexed.release", indexed->vtbl->release(indexed));
    line("palette.release", palette->vtbl->release(palette));
    line("copy.release", copy->vtbl->release(copy));
    line("image.release", image->vtbl->release(image));
    if (again != NULL) {
        line("again.release", again->vtbl->release(again));
    }
    line("primary.release", primary->vtbl->release(primary));
    line("clipper.release", clipper->vtbl->release(clipper));
    line("dd.release", dd->vtbl->release(dd));
    line("destroy", (DWORD)DestroyWindow(window));
    put("ddraw: done\r\n");
    ExitProcess(42);
}
