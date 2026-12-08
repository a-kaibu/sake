/*
 * DirectDraw の面の GetDC の縦断シナリオ: 32 ビットの面で DC を開き、GDI の SetPixel・GetPixel・
 * FillRect が面のメモリに直に届くこと (Lock して読む)、二度目の GetDC は DDERR_DCALREADYCREATED、
 * DC を開いている面の Lock と Blt は DDERR_SURFACEBUSY、DC を開いていない面の ReleaseDC は
 * DDERR_NODC、8 ビットの面では色が色表の最も近い色になることを書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"
#include "ddraw.h"

#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define DDPCAPS_8BIT 0x4u
#define DDPCAPS_ALLOW256 0x40u
#define DDBLTFX_ARITHSTRETCHY 0x1u

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

/* 32 ビットか 8 ビットのオフスクリーン面を作る。 */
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

/* 面の画素 (x, y) の 32 ビットを Lock して読む。 */
static DWORD pixel32(SURFACE *surface, DWORD x, DWORD y, int bits) {
    DDSURFACEDESC2 d;
    DWORD value = 0xdeadbeef;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr != DD_OK) {
        return 0xdeadbeef;
    }
    if (bits == 32) {
        value = ((DWORD *)d.surface)[y * 8 + x];
    } else {
        value = ((BYTE *)d.surface)[y * (DWORD)d.pitch + x];
    }
    surface->vtbl->unlock(surface, NULL);
    return value;
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *surface;
    SURFACE *other;
    SURFACE *paletted;
    PALETTE *palette = NULL;
    PALETTEENTRY entries[256];
    DWORD i;
    void *dc;
    void *dc2;
    HBRUSH brush;
    RECT rect;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dddc: start\r\n");
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        put("create failed\r\n");
        ExitProcess(1);
    }
    line("create", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8 /*DDSCL_NORMAL*/));

    /* 32 ビットの面。 */
    surface = offscreen(dd, 8, 4, 32);
    line("surf32", surface != NULL ? 0 : 1);
    dc = NULL;
    hr = surface->vtbl->get_dc(surface, &dc);
    line("getdc", (DWORD)hr);
    line("getdc.nonnull", dc != NULL ? 1 : 0);

    /* GDI の描画は面のメモリに直に届く。 */
    line("pix.ret", (DWORD)SetPixel((HDC)dc, 1, 1, 0x00F020FFu));
    line("pix.get", (DWORD)GetPixel((HDC)dc, 1, 1));
    brush = CreateSolidBrush(0x00000080u);
    SelectObject((HDC)dc, brush);
    rect.left = 2;
    rect.top = 0;
    rect.right = 5;
    rect.bottom = 2;
    line("fill", (DWORD)FillRect((HDC)dc, &rect, brush));

    /* 誤りの答え。 */
    dc2 = NULL;
    line("twice", (DWORD)surface->vtbl->get_dc(surface, &dc2));
    {
        DDSURFACEDESC2 d;
        zero(&d, sizeof d);
        d.size = sizeof d;
        line("busy.lock", (DWORD)surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL));
    }
    other = offscreen(dd, 8, 4, 32);
    line("busy.blt", (DWORD)surface->vtbl->blt(surface, NULL, other, NULL, DDBLT_WAIT, NULL));
    line("busy.bltsrc", (DWORD)other->vtbl->blt(other, NULL, surface, NULL, DDBLT_WAIT, NULL));
    line("reldc.wrong", (DWORD)surface->vtbl->release_dc(surface, (void *)0x1234));
    line("reldc", (DWORD)surface->vtbl->release_dc(surface, dc));
    /* DC を返した後: 書いた画素が面のメモリに届いている。 */
    put("through.pixel=");
    put_hex(pixel32(surface, 1, 1, 32));
    put("\r\n");
    put("fill.pixel=");
    put_hex(pixel32(surface, 3, 1, 32));
    put("\r\n");
    put("fill.outside=");
    put_hex(pixel32(surface, 5, 1, 32));
    put("\r\n");
    line("reldc.again", (DWORD)surface->vtbl->release_dc(surface, dc));
    /* DC を返した後は Lock できる。 */
    {
        DDSURFACEDESC2 d;
        zero(&d, sizeof d);
        d.size = sizeof d;
        hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL);
        line("after.lock", (DWORD)hr);
        if (hr == DD_OK) {
            surface->vtbl->unlock(surface, NULL);
        }
    }
    line("release.other", (DWORD)other->vtbl->release(other));

    /* 8 ビットの面 (色表付き): 色は色表の最も近い色になる。 */
    paletted = offscreen(dd, 8, 4, 8);
    line("surf8", paletted != NULL ? 0 : 1);
    zero(entries, sizeof entries);
    entries[0].red = 0;
    entries[0].green = 0;
    entries[0].blue = 0;
    entries[1].red = 0xff;
    entries[1].green = 0;
    entries[1].blue = 0;
    entries[2].red = 0;
    entries[2].green = 0xff;
    entries[2].blue = 0;
    entries[3].red = 0;
    entries[3].green = 0;
    entries[3].blue = 0xff;
    for (i = 4; i < 256; i++) {
        entries[i].red = (BYTE)i;
        entries[i].green = (BYTE)i;
        entries[i].blue = (BYTE)i;
    }
    hr = dd->vtbl->create_palette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, entries, &palette, NULL);
    line("palette", (DWORD)hr);
    line("setpal", (DWORD)paletted->vtbl->set_palette(paletted, palette));
    dc = NULL;
    line("getdc8", (DWORD)paletted->vtbl->get_dc(paletted, &dc));
    /* ほぼ赤 (0xf0, 0x10, 0x10) は赤の項目になる。 */
    SetPixel((HDC)dc, 0, 0, 0x001010f0u);
    put("q.pixel=");
    put_hex((DWORD)GetPixel((HDC)dc, 0, 0));
    put("\r\n");
    line("reldc8", (DWORD)paletted->vtbl->release_dc(paletted, dc));
    put("q.mem=");
    put_hex(pixel32(paletted, 0, 0, 8));
    put("\r\n");

    line("release.palette", (DWORD)palette->vtbl->release(palette));
    line("release.paletted", (DWORD)paletted->vtbl->release(paletted));
    line("release.surface", (DWORD)surface->vtbl->release(surface));
    line("release.dd", (DWORD)dd->vtbl->release(dd));
    put("dddc: end\r\n");
    ExitProcess(42);
}
