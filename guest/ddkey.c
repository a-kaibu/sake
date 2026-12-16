/*
 * DirectDraw の Blt の色のキーの縦断シナリオ: DDBLT_KEYSRC は転送元の面のキーと同じ画素を写さない
 * (透かす)、キーを決めていない転送元なら DDERR_INVALIDPARAMS、宛先のキー (DDCKEY_DESTBLT) は
 * SetColorKey の時点で 0x887600dc、宛先のキーのみの転送は DDERR_INVALIDPARAMS。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define DDBLT_WAITF 0x01000000u
#define DDBLT_KEYSRCF 0x00008000u
#define DDBLT_KEYDESTF 0x00002000u
#define DDCKEY_SRCBLTF 0x8u
#define DDCKEY_DESTBLTF 0x2u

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

/* 画素 (x, y) の 32 ビットを Lock して読む。 */
static DWORD pixel(SURFACE *surface, DWORD x, DWORD y) {
    DDSURFACEDESC2 d;
    DWORD value = 0xdeadbeef;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return 0xdeadbeef;
    }
    value = ((DWORD *)d.surface)[y * 8 + x];
    surface->vtbl->unlock(surface, NULL);
    return value;
}

/* 画素 (x, y) に 32 ビットを Lock して書く。 */
static void poke(SURFACE *surface, DWORD x, DWORD y, DWORD value) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return;
    }
    ((DWORD *)d.surface)[y * 8 + x] = value;
    surface->vtbl->unlock(surface, NULL);
}

/* 既存の実機記録を変えずに、kikizake ddraw の追加条件を実機・sake の両方で検査する。 */
static void check(const char *label, DWORD actual, DWORD expected) {
    if (actual != expected) {
        line(label, actual);
        ExitProcess(1);
    }
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *src;
    SURFACE *dst;
    DDCOLORKEY key;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddkey: start\r\n");
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        put("create failed\r\n");
        ExitProcess(1);
    }
    line("create", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8 /*DDSCL_NORMAL*/));

    src = offscreen(dd, 8, 8);
    dst = offscreen(dd, 8, 8);
    line("surfaces", src != NULL && dst != NULL);
    /* 転送元: 全部 0x111111、(0,0) と (3,2) がキーの色 0xff00ff。転送先: 全部 0x222222。 */
    {
        DWORD x;
        DWORD y;
        for (y = 0; y < 8; y++) {
            for (x = 0; x < 8; x++) {
                poke(src, x, y, 0x00111111u);
                poke(dst, x, y, 0x00222222u);
            }
        }
    }
    poke(src, 0, 0, 0x00ff00ffu);
    poke(src, 3, 2, 0x00ff00ffu);

    /* キーを決める前の KEYSRC は INVALIDPARAMS。 */
    line("keysrc.nokey", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF | DDBLT_KEYSRCF, NULL));
    /* edge-key-unset: BltFast も失敗を返し、ゲストを止めず、書き込まない。 */
    check("fast.nokey", (DWORD)dst->vtbl->blt_fast(dst, 0, 0, src, NULL, DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY), 0x80070057u);
    check("fast.nokey.pixel", pixel(dst, 1, 1), 0x00222222u);
    /* 両フラグはキーを要求せず、未設定でも転送できる。 */
    {
        DDRECT one = {1, 1, 2, 2};
        check("fast.both.unset", (DWORD)dst->vtbl->blt_fast(dst, 1, 1, src, &one, DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY), DD_OK);
        check("fast.both.unset.copy", pixel(dst, 1, 1), 0x00111111u);
        poke(dst, 1, 1, 0x00222222u);
    }
    /* 宛先のキーは決められない。 */
    key.low = 0x222222u;
    key.high = 0x222222u;
    line("setkey.dest", (DWORD)dst->vtbl->set_color_key(dst, DDCKEY_DESTBLTF, &key));
    /* 転送元のキーを決める。 */
    key.low = 0x00ff00ffu;
    key.high = 0x00ff00ffu;
    line("setkey.src", (DWORD)src->vtbl->set_color_key(src, DDCKEY_SRCBLTF, &key));
    /* 宛先のキーの転送は DDERR_INVALIDPARAMS。 */
    line("blt.keydest", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF | DDBLT_KEYDESTF, NULL));
    /* 転送元のキーで透かす: (0,0) と (3,2) は転送先のまま、他は写る。 */
    {
        DDCOLORKEY got;
        got.low = 0xdeadbeefu;
        got.high = 0xdeadbeefu;
        line("getkey.set", (DWORD)src->vtbl->get_color_key(src, DDCKEY_SRCBLTF, &got));
        put("getkey.low=");
        put_hex(got.low);
        put("\r\n");
        put("getkey.high=");
        put_hex(got.high);
        put("\r\n");
        line("getkey.none", (DWORD)dst->vtbl->get_color_key(dst, DDCKEY_SRCBLTF, &got));
        line("getkey.flags", (DWORD)src->vtbl->get_color_key(src, 0, &got));
    }
    line("blt.keysrc", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF | DDBLT_KEYSRCF, NULL));
    put("p00=");
    put_hex(pixel(dst, 0, 0));
    put("\r\n");
    put("p11=");
    put_hex(pixel(dst, 1, 1));
    put("\r\n");
    put("p32=");
    put_hex(pixel(dst, 3, 2));
    put("\r\n");
    /* 転送元だけを指定: 全 32 ビットが一致する画素だけを透かす。 */
    poke(dst, 1, 1, 0x00222222u);
    poke(src, 2, 1, 0x7fff00ffu);
    line("fast.srccolorkey", (DWORD)dst->vtbl->blt_fast(dst, 0, 0, src, NULL, DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY));
    check("fast.src.key", pixel(dst, 0, 0), 0x00222222u);
    check("fast.src.copy", pixel(dst, 1, 1), 0x00111111u);
    check("fast.src.high", pixel(dst, 2, 1), 0x7fff00ffu);
    poke(dst, 1, 1, 0x00222222u);
    line("fast.destcolorkey", (DWORD)dst->vtbl->blt_fast(dst, 0, 0, src, NULL, DDBLTFAST_WAIT | DDBLTFAST_DESTCOLORKEY));
    check("fast.dest.no-copy", pixel(dst, 1, 1), 0x00222222u);
    /* 実機: 両指定はキーの画素も写す。全ビット一致する画素で転送元だけの指定と区別する。 */
    poke(dst, 2, 1, 0x00222222u);
    check("fast.both", (DWORD)dst->vtbl->blt_fast(dst, 0, 0, src, NULL, DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY), DD_OK);
    check("fast.both.key", pixel(dst, 0, 0), 0x00ff00ffu);
    check("fast.both.copy", pixel(dst, 1, 1), 0x00111111u);
    check("fast.both.high", pixel(dst, 2, 1), 0x7fff00ffu);
    /* キーを決めない転送なら全部写る。 */
    line("blt.plain", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF, NULL));
    put("plain00=");
    put_hex(pixel(dst, 0, 0));
    put("\r\n");
    line("release.src", (DWORD)src->vtbl->release(src));
    line("release.dst", (DWORD)dst->vtbl->release(dst));
    line("release.dd", (DWORD)dd->vtbl->release(dd));
    put("ddkey: end\r\n");
    ExitProcess(42);
}
