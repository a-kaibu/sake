/*
 * DirectDraw の拡大と縮小の写像の縦断シナリオ:
 * 位置を符号化した画素 (x または y の番号) を持つ面を、いろいろな大きさの矩形へ Blt で
 * 拡大か縮小して写し、転送先の画素が転送元のどの番号から来たかを一列に書く。
 * 横の写像、縦の写像、横縦の同時の写像を確かめる。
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

#define DDBLT_WAITF 0x01000000u

/* 横の写像: 転送元の行 0 に x の番号を入れ、幅 sw を幅 dw へ写して、転送先の行 0 の番号を書く。 */
static void xcase(SURFACE *dst, SURFACE *src, DWORD sw, DWORD dw) {
    DWORD *sp = bits(src);
    DWORD *dp;
    DWORD x;
    DDRECT from;
    DDRECT to;
    HRESULT hr;
    put("x ");
    put_hex(sw);
    put(" ");
    put_hex(dw);
    put(" ");
    for (x = 0; x < 16; x++) {
        sp[x] = x;
    }
    unlock(src);
    dp = bits(dst);
    for (x = 0; x < 16 * 8; x++) {
        dp[x] = 0xFFu;
    }
    unlock(dst);
    from = rc(0, 0, (LONG)sw, 1);
    to = rc(0, 0, (LONG)dw, 1);
    hr = (HRESULT)dst->vtbl->blt(dst, &to, src, &from, DDBLT_WAITF, NULL);
    put_hex((DWORD)hr);
    put(" ");
    dp = bits(dst);
    for (x = 0; x < dw; x++) {
        put_hex(dp[x]);
        if (x + 1 != dw) {
            put(" ");
        }
    }
    put("\r\n");
    unlock(dst);
}

/* 縦の写像: 転送元の列 0 に y の番号を入れ、高さ sh を高さ dh へ写して、転送先の列 0 の番号を書く。 */
static void ycase(SURFACE *dst, SURFACE *src, DWORD sh, DWORD dh) {
    DWORD *sp = bits(src);
    DWORD *dp;
    DWORD y;
    DDRECT from;
    DDRECT to;
    HRESULT hr;
    put("y ");
    put_hex(sh);
    put(" ");
    put_hex(dh);
    put(" ");
    for (y = 0; y < 8; y++) {
        sp[y * 16] = y;
    }
    unlock(src);
    dp = bits(dst);
    for (y = 0; y < 16 * 8; y++) {
        dp[y] = 0xFFu;
    }
    unlock(dst);
    from = rc(0, 0, 1, (LONG)sh);
    to = rc(0, 0, 1, (LONG)dh);
    hr = (HRESULT)dst->vtbl->blt(dst, &to, src, &from, DDBLT_WAITF, NULL);
    put_hex((DWORD)hr);
    put(" ");
    dp = bits(dst);
    for (y = 0; y < dh; y++) {
        put_hex(dp[y * 16]);
        if (y + 1 != dh) {
            put(" ");
        }
    }
    put("\r\n");
    unlock(dst);
}

/* 横縦の同時: 転送元に x + y * 16 を入れ、横は縮小・縦は拡大に写して、転送先の各行を書く。 */
static void xycase(SURFACE *dst, SURFACE *src) {
    DWORD *sp = bits(src);
    DWORD *dp;
    DWORD x;
    DWORD y;
    DDRECT from;
    DDRECT to;
    HRESULT hr;
    put("xy ");
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16; x++) {
            sp[y * 16 + x] = x + y * 16;
        }
    }
    unlock(src);
    dp = bits(dst);
    for (x = 0; x < 16 * 8; x++) {
        dp[x] = 0xFFu;
    }
    unlock(dst);
    from = rc(0, 0, 5, 4);
    to = rc(0, 0, 3, 2);
    hr = (HRESULT)dst->vtbl->blt(dst, &to, src, &from, DDBLT_WAITF, NULL);
    put_hex((DWORD)hr);
    put(" ");
    dp = bits(dst);
    for (y = 0; y < 2; y++) {
        for (x = 0; x < 3; x++) {
            put_hex(dp[y * 16 + x]);
            put(" ");
        }
    }
    put("\r\n");
    unlock(dst);
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *src;
    SURFACE *dst;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddstretch: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    if (dd == NULL) {
        ExitProcess(42);
    }
    line("coop", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, DDSCL_NORMAL));
    src = offscreen(dd, 16, 8);
    dst = offscreen(dd, 16, 8);
    line("surfaces", src != NULL && dst != NULL);
    if (src == NULL || dst == NULL) {
        ExitProcess(42);
    }
    /* 横: 縮小 (商と剰余のいろいろ) と整数倍の拡大。非整数倍の拡大は実機の描画基盤で
       結果が変わる (kikizake の計測機とこの機械で違う) ので、ここでは確かめない。 */
    xcase(dst, src, 5, 2);
    xcase(dst, src, 4, 3);
    xcase(dst, src, 8, 5);
    xcase(dst, src, 9, 4);
    xcase(dst, src, 7, 2);
    xcase(dst, src, 6, 5);
    xcase(dst, src, 2, 4);
    xcase(dst, src, 3, 6);
    xcase(dst, src, 2, 6);
    xcase(dst, src, 3, 3);
    /* 縦。 */
    ycase(dst, src, 5, 2);
    ycase(dst, src, 7, 3);
    ycase(dst, src, 2, 4);
    /* 横縦の同時 (両方とも縮小)。 */
    xycase(dst, src);
    dst->vtbl->release(dst);
    src->vtbl->release(src);
    dd->vtbl->release(dd);
    put("ddstretch: end\r\n");
    ExitProcess(42);
}
