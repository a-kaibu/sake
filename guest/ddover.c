/*
 * DirectDraw の重なり合う転送 (同じ面の中の Blt / BltFast) の縦断シナリオ:
 * 位置を符号化した画素 (x + y * 16) で埋めた面の中で、重なる矩形をいろいろな向きに
 * 転送し、影響のある行を読む。正しい転写 (転送元を先に全部読んだのと同じ結果) か、
 * 順序の出る写し方か、Blt と BltFast で違うか、を書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_SYSTEMMEMORY 0x800u

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static SURFACE *offscreen(DD *dd, DWORD width, DWORD height) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.width = width;
    d.height = height;
    zero(&d.format, sizeof d.format);
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    if (dd->vtbl->create_surface(dd, &d, &surface, NULL) != DD_OK) {
        return NULL;
    }
    return surface;
}

static DDRECT rc(LONG l, LONG t, LONG r, LONG b) {
    DDRECT out;
    out.left = l;
    out.top = t;
    out.right = r;
    out.bottom = b;
    return out;
}

/* 画素メモリを Lock して得る。 */
static DWORD *bits(SURFACE *surface) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return NULL;
    }
    return (DWORD *)d.surface;
}

static void unlock(SURFACE *surface) {
    surface->vtbl->unlock(surface, NULL);
}

/* 位置を符号化した値で埋める: (x, y) = x + y * 16。 */
static void encode(SURFACE *surface) {
    DWORD *pixels = bits(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            pixels[y * 16 + x] = x + y * 16;
        }
    }
    unlock(surface);
}

/* 行 y の画素を一列に書く。 */
static void row(SURFACE *surface, DWORD y) {
    DWORD *pixels = bits(surface);
    DWORD x;
    if (pixels == NULL) {
        return;
    }
    for (x = 0; x < 16; x++) {
        put_hex(pixels[y * 16 + x]);
        if (x != 15) {
            put(" ");
        }
    }
    put("\r\n");
    unlock(surface);
}

/* 影響のある行 (1..7) を書く。 */
static void dump(SURFACE *surface) {
    DWORD y;
    for (y = 1; y <= 7; y++) {
        row(surface, y);
    }
}

#define DDBLT_WAITF 0x01000000u

/* src (2,2)-(6,6) を dst (dx,2) へ Blt して行を書く。 */
static void sweep(const char *name, SURFACE *surface, LONG dx, LONG dy, int fast) {
    DDRECT from;
    DDRECT to;
    HRESULT hr;
    encode(surface);
    from = rc(2, 2, 6, 6);
    if (fast) {
        hr = (HRESULT)surface->vtbl->blt_fast(surface, (DWORD)dx, (DWORD)dy, surface, &from, DDBLTFAST_WAIT);
    } else {
        to = rc(dx, dy, dx + 4, dy + 4);
        hr = (HRESULT) surface->vtbl->blt(surface, &to, surface, &from, DDBLT_WAITF, NULL);
    }
    line(name, (DWORD)hr);
    dump(surface);
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddover: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    if (dd == NULL) {
        ExitProcess(42);
    }
    line("coop", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, DDSCL_NORMAL));
    surface = offscreen(dd, 16, 16);
    line("surface", surface != NULL);
    if (surface == NULL) {
        ExitProcess(42);
    }

    /* 右へ重なる: src (2,2)-(6,6) → dst (4,2)-(8,6)。 */
    sweep("blt.right", surface, 4, 2, 0);
    /* 左へ重なる。 */
    sweep("blt.left", surface, 1, 2, 0);
    /* 下へ重なる。 */
    sweep("blt.down", surface, 2, 4, 0);
    /* 上へ重なる。 */
    sweep("blt.up", surface, 2, 1, 0);
    /* 右下へ重なる。 */
    sweep("blt.diag", surface, 4, 4, 0);
    /* BltFast でも右へ重なる。 */
    sweep("fast.right", surface, 4, 2, 1);
    /* BltFast で下へ。 */
    sweep("fast.down", surface, 2, 4, 1);

    line("rel.surface", (DWORD)surface->vtbl->release(surface));
    line("rel.dd", (DWORD)dd->vtbl->release(dd));
    put("ddover: end\r\n");
    ExitProcess(42);
}
