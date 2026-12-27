/*
 * 全画面の排他の DirectDraw の主面 (クリッパ無し) に書いた画素が、ウィンドウの DC に出るか。
 *
 * 32・16・8 ビットの 640×480 の表示モードで、主面・裏の面・形式を指さない面の記述と参照の数を書き、主面への塗り・Blt・BltFast・Lock・GetDC と、裏の面を持つ
 * 主面の Flip の前後に、画面全体のウィンドウの DC の GetPixel で色を読む。色表の書き換えが出るかも読む。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

#define SW_SHOWNORMAL 1
#define DDSCAPS_FLIP 0x10u
#define DDSCAPS_COMPLEX 0x8u
#define DDSCAPS_BACKBUFFER 0x4u
#define DDSD_BACKBUFFERCOUNT 0x20u
#define DDFLIP_WAIT 0x1u

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

IMPORT void WINAPI Sleep(DWORD milliseconds);

static HWND window;
static DD *dd;

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void settle(void) {
    MSG msg;
    int round;
    for (round = 0; round < 10; round++) {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        Sleep(20);
    }
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* ウィンドウの DC の三点。 */
static void seen(const char *name) {
    static const int SPOTS[3][2] = {{1, 1}, {100, 60}, {639, 479}};
    HDC mine;
    int i;
    settle();
    mine = GetDC(window);
    put(name);
    for (i = 0; i < 3; i++) {
        put(" ");
        put_hex(GetPixel(mine, SPOTS[i][0], SPOTS[i][1]));
    }
    put("\r\n");
    ReleaseDC(window, mine);
}

/* 面の記述の大きさ・行の幅・形式と、参照の数。 */
static void described(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    put(name);
    word("desc", (DWORD)surface->vtbl->get_surface_desc(surface, &d));
    word("width", d.width);
    word("height", d.height);
    word("pitch", (DWORD)d.pitch);
    word("format", d.format.flags);
    word("bits", d.format.bit_count);
    word("red", d.format.red_mask);
    word("green", d.format.green_mask);
    word("blue", d.format.blue_mask);
    surface->vtbl->add_ref(surface);
    word("refs", surface->vtbl->release(surface));
    put("\r\n");
}

static void fill(const char *name, SURFACE *onto, DWORD value) {
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = value;
    line(name, (DWORD)onto->vtbl->blt(onto, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx));
}

/* 画面と同じ形式の、64×48 のシステムメモリの面を作り、全体を `value` にする。 */
static SURFACE *sprite(DWORD value) {
    DDSURFACEDESC2 d;
    SURFACE *made = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.width = 64;
    d.height = 48;
    line("sprite", (DWORD)dd->vtbl->create_surface(dd, &d, &made, NULL));
    described("sprite.desc", made);
    fill("sprite.fill", made, value);
    return made;
}

static HRESULT make_primary(SURFACE **primary, DWORD backs) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    if (backs != 0) {
        d.flags |= DDSD_BACKBUFFERCOUNT;
        d.back_buffer_count = backs;
        d.caps.caps |= DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    }
    return dd->vtbl->create_surface(dd, &d, primary, NULL);
}

/* 裏の面の無い主面へ、塗り・Blt・BltFast・Lock・GetDC で書く。`red`・`green`・`blue` は画素の値。 */
static void single(DWORD red, DWORD green, DWORD blue) {
    SURFACE *primary = NULL;
    SURFACE *image;
    DDSURFACEDESC2 d;
    DDRECT to = {90, 40, 154, 88};
    HDC dc;
    HBRUSH brush;
    RECT mark = {0, 0, 10, 10};
    line("single", (DWORD)make_primary(&primary, 0));
    described("single.desc", primary);
    fill("single.fill", primary, red);
    seen("single.filled");
    image = sprite(green);
    line("single.blt", (DWORD)primary->vtbl->blt(primary, &to, image, NULL, DDBLT_WAIT, NULL));
    seen("single.blted");
    line("single.bltfast", (DWORD)primary->vtbl->blt_fast(primary, 0, 0, image, NULL, DDBLTFAST_WAIT));
    seen("single.bltfasted");
    zero(&d, sizeof d);
    d.size = sizeof d;
    line("single.lock", (DWORD)primary->vtbl->lock(primary, NULL, &d, DDLOCK_WAIT, NULL));
    if (d.surface != NULL) {
        BYTE *row = (BYTE *)d.surface + 60 * d.pitch;
        DWORD i;
        for (i = 0; i < d.format.bit_count / 8; i++) {
            row[100 * (d.format.bit_count / 8) + i] = (BYTE)(blue >> (8 * i));
        }
        word("single.pitch", (DWORD)d.pitch);
        word("bits", d.format.bit_count);
        put("\r\n");
        seen("single.locked");
        line("single.unlock", (DWORD)primary->vtbl->unlock(primary, NULL));
        seen("single.unlocked");
    }
    dc = NULL;
    line("single.getdc", (DWORD)primary->vtbl->get_dc(primary, (void **)&dc));
    if (dc != NULL) {
        brush = CreateSolidBrush(0x00336699u);
        FillRect(dc, &mark, brush);
        DeleteObject(brush);
        seen("single.drawn");
        line("single.releasedc", (DWORD)primary->vtbl->release_dc(primary, dc));
        seen("single.released");
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("single.reread", (DWORD)primary->vtbl->lock(primary, NULL, &d, DDLOCK_WAIT, NULL));
        if (d.surface != NULL) {
            const BYTE *at = (const BYTE *)d.surface + d.pitch + d.format.bit_count / 8;
            line("single.reread.pixel", at[0] | (DWORD)at[1] << 8);
            line("single.reread.unlock", (DWORD)primary->vtbl->unlock(primary, NULL));
        }
    }
    line("image.release", image->vtbl->release(image));
    line("single.release", primary->vtbl->release(primary));
    seen("single.gone");
}

/* 裏の面を一つ持つ主面の Flip。 */
static void flipped(DWORD red, DWORD green, DWORD blue) {
    SURFACE *primary = NULL;
    SURFACE *back = NULL;
    DDSCAPS2 caps;
    line("chain", (DWORD)make_primary(&primary, 1));
    zero(&caps, sizeof caps);
    caps.caps = DDSCAPS_BACKBUFFER;
    line("chain.back", (DWORD)primary->vtbl->get_attached_surface(primary, &caps, &back));
    described("chain.desc", primary);
    described("back.desc", back);
    fill("chain.front.fill", primary, red);
    seen("chain.front.filled");
    fill("chain.back.fill", back, green);
    seen("chain.back.filled");
    line("chain.flip", (DWORD)primary->vtbl->flip(primary, NULL, DDFLIP_WAIT));
    seen("chain.flipped");
    fill("chain.back.again", back, blue);
    seen("chain.back.after");
    line("chain.flip.again", (DWORD)primary->vtbl->flip(primary, NULL, DDFLIP_WAIT));
    seen("chain.flipped.again");
    line("chain.release", primary->vtbl->release(primary));
    seen("chain.gone");
}

/* 8 ビットの表示モードで、色表の番号を書いた主面の色を、色表の書き換えの前後で読む。 */
static void indexed(void) {
    static PALETTEENTRY entries[256];
    PALETTE *palette = NULL;
    SURFACE *primary = NULL;
    DWORD i;
    for (i = 0; i < 256; i++) {
        entries[i].red = (BYTE)i;
        entries[i].green = (BYTE)(255 - i);
        entries[i].blue = 0x40;
        entries[i].flags = 0;
    }
    line("palette", (DWORD)dd->vtbl->create_palette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, entries, &palette, NULL));
    line("indexed", (DWORD)make_primary(&primary, 0));
    described("indexed.desc", primary);
    line("indexed.set_palette", (DWORD)primary->vtbl->set_palette(primary, palette));
    fill("indexed.fill", primary, 0x21);
    seen("indexed.filled");
    entries[0x21].red = 0xf0;
    entries[0x21].green = 0x10;
    entries[0x21].blue = 0x80;
    line("indexed.entries", (DWORD)palette->vtbl->set_entries(palette, 0, 0x21, 1, &entries[0x21]));
    seen("indexed.changed");
    line("indexed.release", primary->vtbl->release(primary));
    line("palette.release", palette->vtbl->release(palette));
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfull: start\r\n");
    zero(&wc, sizeof wc);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeFull";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeFull", "full", WS_POPUP, 0, 0, 640, 480, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    line("window", window != NULL);
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    line("mode32", (DWORD)dd->vtbl->set_display_mode(dd, 640, 480, 32, 0, 0));
    single(0x00ff0000u, 0x0000ff00u, 0x000000ffu);
    flipped(0x00c04020u, 0x0020c040u, 0x004020c0u);
    line("mode16", (DWORD)dd->vtbl->set_display_mode(dd, 640, 480, 16, 0, 0));
    single(0xf800u, 0x07e0u, 0x001fu);
    flipped(0x8410u, 0x1234u, 0xabcdu);
    line("mode8", (DWORD)dd->vtbl->set_display_mode(dd, 640, 480, 8, 0, 0));
    indexed();
    line("restore", (DWORD)dd->vtbl->restore_display_mode(dd));
    line("normal", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    line("dd.release", dd->vtbl->release(dd));
    line("destroy", (DWORD)DestroyWindow(window));
    put("ddfull: exit\r\n");
    ExitProcess(42);
}
