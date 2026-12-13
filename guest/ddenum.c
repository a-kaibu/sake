/*
 * DirectDraw 7 の列挙と残量の照会: EnumDisplayModes・GetAvailableVidMem・
 * GetScanLine・GetVerticalBlankStatus の規則を測る。
 *
 * 走査線や垂直帰線は時刻で変わるので、戻り値の形だけ測る。表示モードの列挙は
 * 参照機で安定しているので個数と最初の幾つかを写す。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static DWORD modes_count;
static DWORD modes_first[400];

/* EnumDisplayModes のコールバック — 最初の 4 つの大きさと深さを記録する。 */
static HRESULT WINAPI modes_cb(DDSURFACEDESC2 *desc, void *ctx) {
    (void)ctx;
    if (modes_count < 128) {
        modes_first[modes_count * 3] = desc->width;
        modes_first[modes_count * 3 + 1] = desc->height;
        modes_first[modes_count * 3 + 2] = desc->format.bit_count;
    }
    modes_count = modes_count + 1;
    return 1;
}

/* リフレッシュ率を記録するコールバック — 最初の 8 つ。 */
static DWORD refr[8];
static HRESULT WINAPI refr_cb(DDSURFACEDESC2 *desc, void *ctx) {
    (void)ctx;
    if (modes_count < 8) {
        refr[modes_count] = desc->refresh_rate;
    }
    modes_count = modes_count + 1;
    return 1;
}

/* 止めるコールバック — 1 つ目で 0 を返す。 */
static HRESULT WINAPI modes_stop_cb(DDSURFACEDESC2 *desc, void *ctx) {
    (void)desc;
    (void)ctx;
    modes_count = modes_count + 1;
    return 0;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    HRESULT hr;
    DWORD total;
    DWORD avail;
    DWORD scanline;
    DWORD vblank;
    DWORD i;
    DDSCAPS2 caps;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));

    /* EnumDisplayModes — 全列挙 */
    modes_count = 0;
    line("edm", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, NULL, NULL, modes_cb));
    line("edm-n", modes_count);
    for (i = 0; i < modes_count && i < 128; i = i + 1) {
        put("edm.");
        put_hex(i);
        put("=");
        put_hex(modes_first[i * 3]);
        put(",");
        put_hex(modes_first[i * 3 + 1]);
        put(",");
        put_hex(modes_first[i * 3 + 2]);
        put("\r\n");
    }

    /* 1 つ目で止める */
    modes_count = 0;
    line("edm-stop", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, NULL, NULL, modes_stop_cb));
    line("edm-stop-n", modes_count);

    /* 旗つきの列挙 */
    modes_count = 0;
    line("edm-f1", (DWORD)dd7->vtbl->enum_display_modes(dd7, 1, NULL, NULL, modes_cb));
    line("edm-f1-n", modes_count);
    modes_count = 0;
    line("edm-f2", (DWORD)dd7->vtbl->enum_display_modes(dd7, 2, NULL, NULL, modes_cb));
    line("edm-f2-n", modes_count);
    modes_count = 0;
    line("edm-f4", (DWORD)dd7->vtbl->enum_display_modes(dd7, 4, NULL, NULL, modes_cb));
    line("edm-f4-n", modes_count);

    /* 幅と高さで絞る記述 — 640x480 に合うものだけ */
    {
        DDSURFACEDESC2 filter;
        for (i = 0; i < sizeof(filter); i = i + 1) { ((char *)&filter)[i] = 0; }
        filter.size = sizeof(filter);
        filter.flags = DDSD_WIDTH | DDSD_HEIGHT;
        filter.width = 640;
        filter.height = 480;
        modes_count = 0;
        line("edm-wh", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-wh-n", modes_count);
        /* 存在しない大きさ */
        filter.width = 633;
        filter.height = 477;
        modes_count = 0;
        line("edm-whx", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-whx-n", modes_count);
        /* 大きさ 0 の記述 */
        filter.size = 0;
        modes_count = 0;
        line("edm-size0", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-size0-n", modes_count);
    }

    /* 旗 1 のリフレッシュ率 — 最初の 8 件 */
    modes_count = 0;
    line("edm-f1r", (DWORD)dd7->vtbl->enum_display_modes(dd7, 1, NULL, NULL, refr_cb));
    for (i = 0; i < 8; i = i + 1) {
        put("edm-f1r.");
        put_hex(i);
        put("=");
        put_hex(refr[i]);
        put("\r\n");
    }
    /* 深度で絞る — 8 ビットだけ */
    {
        DDSURFACEDESC2 filter;
        for (i = 0; i < sizeof(filter); i = i + 1) { ((char *)&filter)[i] = 0; }
        filter.size = sizeof(filter);
        filter.flags = DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        filter.width = 640;
        filter.height = 480;
        filter.format.size = sizeof(filter.format);
        filter.format.flags = DDPF_RGB;
        filter.format.bit_count = 8;
        modes_count = 0;
        line("edm-bpp8", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-bpp8-n", modes_count);
        /* 深度 32 — 幅と高さは合う */
        filter.format.bit_count = 32;
        modes_count = 0;
        line("edm-bpp32", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-bpp32-n", modes_count);
        /* 幅だけ — 高さのビットを外す */
        filter.flags = DDSD_WIDTH;
        modes_count = 0;
        line("edm-wonly", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        line("edm-wonly-n", modes_count);
        /* 大きさのバリエーション */
        filter.flags = DDSD_WIDTH | DDSD_HEIGHT;
        filter.format.bit_count = 32;
        filter.size = 0x24;
        modes_count = 0;
        line("edm-size24", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
        filter.size = 0x78;
        modes_count = 0;
        line("edm-size78", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, &filter, NULL, modes_cb));
    }

    /* コールバック NULL */
    line("edm-null", (DWORD)dd7->vtbl->enum_display_modes(dd7, 0, NULL, NULL, NULL));

    /* GetAvailableVidMem — ビデオメモリの残量 */
    total = 0xdeadbeef;
    avail = 0xdeadbeef;
    caps.caps = 0x1000;
    caps.caps2 = 0;
    caps.caps3 = 0;
    caps.caps4 = 0;
    line("vidmem", (DWORD)dd7->vtbl->get_available_vid_mem(dd7, &caps, &total, &avail));
    put("vidmem=");
    put_hex(total);
    put(",");
    put_hex(avail);
    put("\r\n");

    /* caps 0 では */
    total = 0xdeadbeef;
    avail = 0xdeadbeef;
    caps.caps = 0;
    line("vidmem0", (DWORD)dd7->vtbl->get_available_vid_mem(dd7, &caps, &total, &avail));
    put("vidmem0=");
    put_hex(total);
    put(",");
    put_hex(avail);
    put("\r\n");

    /* 走査線と垂直帰線 — 値は時刻で変わるので戻り値だけ */
    scanline = 0;
    line("scanline", (DWORD)dd7->vtbl->get_scan_line(dd7, &scanline));
    vblank = 0;
    line("vblank", (DWORD)dd7->vtbl->get_vertical_blank_status(dd7, (BOOL *)&vblank));

    ExitProcess(42);
    return 42;
}
