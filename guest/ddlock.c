/*
 * DirectDraw の Lock の矩形の意味論の縦断シナリオ: ピッチのそろえ方、重ならない矩形は同時に
 * Lock できて重なる矩形は DDERR_SURFACEBUSY、Unlock は NULL なら全部外し矩形なら Lock と
 * 同じものだけ外す (違えば DDERR_NOTLOCKED)、空か面の外へ出る矩形は DDERR_INVALIDPARAMS、
 * ことを書く。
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

/* オフスクリーン面を作る。 */
static SURFACE *offscreen(DD *dd, DWORD width, DWORD height, DWORD bits) {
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
    if (bits == 32) {
        d.format.flags = DDPF_RGB;
        d.format.bit_count = 32;
        d.format.red_mask = 0x00FF0000u;
        d.format.green_mask = 0x0000FF00u;
        d.format.blue_mask = 0x000000FFu;
    } else {
        d.format.flags = DDPF_RGB | DDPF_PALETTEINDEXED8;
        d.format.bit_count = 8;
    }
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

/* Lock してピッチを出し、成功なら Unlock する。 */
static void probe(SURFACE *surface, const char *name, DDRECT *rect) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, rect, &d, DDLOCK_WAIT, NULL);
    put(name);
    put(".hr=");
    put_hex((DWORD)hr);
    put("\r\n");
    if (hr == DD_OK) {
        put(name);
        put(".pitch=");
        put_hex((DWORD)d.pitch);
        put("\r\n");
        line("un", (DWORD)surface->vtbl->unlock(surface, rect));
    }
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *w8;
    SURFACE *w32;
    SURFACE *w3;
    SURFACE *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddlock: start\r\n");
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        put("create failed\r\n");
        ExitProcess(1);
    }
    line("create", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8 /*DDSCL_NORMAL*/));

    /* ピッチ: 幅を変えて深さごとに測る。 */
    w8 = offscreen(dd, 13, 9, 8);
    w32 = offscreen(dd, 5, 2, 32);
    w3 = offscreen(dd, 3, 2, 8);
    line("mk8x13", w8 != NULL);
    probe(w8, "p8x13", NULL);
    probe(w32, "p32x5", NULL);
    probe(w3, "p8x3", NULL);
    w8->vtbl->release(w8);
    w32->vtbl->release(w32);
    w3->vtbl->release(w3);

    /* 矩形の意味論。 */
    surface = offscreen(dd, 8, 8, 32);
    line("mk8", surface != NULL);
    {
        DDRECT a = rc(0, 0, 4, 4);
        DDRECT b = rc(4, 4, 8, 8);
        DDRECT o = rc(2, 2, 6, 6);
        DDRECT wrong = rc(1, 1, 4, 4);
        DDSURFACEDESC2 d;
        void *base;
        /* 重ならない 2 つは同時に Lock できる。 */
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockA", (DWORD)surface->vtbl->lock(surface, &a, &d, DDLOCK_WAIT, NULL));
        base = d.surface;
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockB", (DWORD)surface->vtbl->lock(surface, &b, &d, DDLOCK_WAIT, NULL));
        put("lockB.minusA=");
        put_hex((DWORD)((char *)d.surface - (char *)base));
        put("\r\n");
        /* 重なる 3 つ目と全体は busy。 */
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockOverlap", (DWORD)surface->vtbl->lock(surface, &o, &d, DDLOCK_WAIT, NULL));
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockAllBusy", (DWORD)surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL));
        /* Unlock: 違う矩形は NOTLOCKED、同じ矩形は外れる。 */
        line("unWrong", (DWORD)surface->vtbl->unlock(surface, &wrong));
        line("unA", (DWORD)surface->vtbl->unlock(surface, &a));
        line("unB", (DWORD)surface->vtbl->unlock(surface, &b));
        line("unAgain", (DWORD)surface->vtbl->unlock(surface, &a));
    }
    {
        DDRECT sub = rc(1, 1, 4, 4);
        DDRECT full = rc(0, 0, 8, 8);
        DDRECT empty = rc(3, 3, 3, 5);
        DDRECT inv = rc(4, 4, 2, 6);
        DDRECT neg = rc(-1, 0, 4, 4);
        DDRECT outside = rc(0, 0, 9, 9);
        DDSURFACEDESC2 d;
        /* NULL で Lock して面いっぱいの矩形で外せるか。 */
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockNull", (DWORD)surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL));
        line("unFullRect", (DWORD)surface->vtbl->unlock(surface, &full));
        /* 部分矩形で Lock して NULL で外せるか。 */
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockSub", (DWORD)surface->vtbl->lock(surface, &sub, &d, DDLOCK_WAIT, NULL));
        line("unNull", (DWORD)surface->vtbl->unlock(surface, NULL));
        /* 誤った矩形は DDERR_INVALIDPARAMS。 */
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockEmpty", (DWORD)surface->vtbl->lock(surface, &empty, &d, DDLOCK_WAIT, NULL));
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockInv", (DWORD)surface->vtbl->lock(surface, &inv, &d, DDLOCK_WAIT, NULL));
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockNeg", (DWORD)surface->vtbl->lock(surface, &neg, &d, DDLOCK_WAIT, NULL));
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("lockOut", (DWORD)surface->vtbl->lock(surface, &outside, &d, DDLOCK_WAIT, NULL));
    }
    line("release.surface", (DWORD)surface->vtbl->release(surface));
    line("release.dd", (DWORD)dd->vtbl->release(dd));
    put("ddlock: end\r\n");
    ExitProcess(42);
}
