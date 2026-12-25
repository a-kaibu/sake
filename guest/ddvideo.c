/*
 * ビデオメモリを名指しした面と、絞り込みの記述を渡した表示モードの列挙 (ddraw の IDirectDraw7::CreateSurface と
 * EnumDisplayModes) の縦断シナリオ。体験版 b502b06fe9f1 (QLIE) は、普通の協調レベルで主面を作った後、DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY の
 * 800x600 の面を作って単色で塗り、大きさだけ正しく旗が 0 の記述を渡して表示モードを数える。
 *
 * - plain・video・system・both.*: 面の性質ごとの答え、GetSurfaceDesc の旗・行の幅・性質、塗った後に Lock で読む画素。
 * - modes.*: 記述なし、旗 0 の記述、旗 0 で大きさの欄だけ入れた記述、幅と高さの記述、大きさの違う記述で列挙したモードの数と、
 *   800x600 が見つかったか。表示モードの数は機械と時で変わるので、記述なしの数と同じか、0 か、他かだけを書く。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static DWORD modes;
static DWORD wanted;
static DWORD contexts;

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static HRESULT WINAPI count(DDSURFACEDESC2 *desc, void *context) {
    modes++;
    wanted += desc->width == 800 && desc->height == 600;
    contexts += context == (void *)0x1234;
    return 1;
}

static void surface(const char *name, DD *dd, DWORD caps) {
    DDSURFACEDESC2 desc;
    DDBLTFX fx;
    SURFACE *made = NULL;
    HRESULT hr;
    put(name);
    put("\r\n");
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = 7;
    desc.width = 800;
    desc.height = 600;
    desc.caps.caps = caps;
    hr = dd->vtbl->create_surface(dd, &desc, &made, NULL);
    line("  made", (DWORD)hr);
    if (hr != 0) {
        return;
    }
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    line("  desc", (DWORD)made->vtbl->get_surface_desc(made, &desc));
    line("  flags", desc.flags);
    line("  pitch", (DWORD)desc.pitch);
    line("  caps", desc.caps.caps);
    line("  caps2", desc.caps.caps2);
    line("  bits", desc.format.bit_count);
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = 0x00123456;
    line("  fill", (DWORD)made->vtbl->blt(made, NULL, NULL, NULL, 0x1000400, &fx));
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    line("  lock", (DWORD)made->vtbl->lock(made, NULL, &desc, 1, NULL));
    line("  pixel", ((DWORD *)desc.surface)[0] & 0xFFFFFF);
    line("  unlock", (DWORD)made->vtbl->unlock(made, NULL));
    line("  release", made->vtbl->release(made));
}

static void enumerate(const char *name, DD *dd, DDSURFACEDESC2 *filter, DWORD all) {
    put(name);
    put("\r\n");
    modes = 0;
    wanted = 0;
    contexts = 0;
    line("  result", (DWORD)dd->vtbl->enum_display_modes(dd, 0, filter, (void *)0x1234, count));
    line("  all", all == 0 || modes == all);
    line("  none", modes == 0);
    line("  wanted", wanted != 0);
    line("  contexts", contexts == modes);
}

void entry(void) {
    HRESULT(WINAPI * create)(GUID *, void **, const GUID *, void *);
    DD *dd = NULL;
    DDSURFACEDESC2 filter;
    DWORD all;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddvideo: start\r\n");
    create = (void *)GetProcAddress(LoadLibraryA("ddraw.dll"), "DirectDrawCreateEx");
    line("create", (DWORD)create(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    surface("plain", dd, 0x40);
    surface("video", dd, 0x4040);
    surface("system", dd, 0x840);
    surface("both", dd, 0x4840);
    enumerate("modes.null", dd, NULL, 0);
    all = modes;
    zero(&filter, sizeof filter);
    filter.size = sizeof filter;
    enumerate("modes.empty", dd, &filter, all);
    filter.width = 800;
    filter.height = 600;
    enumerate("modes.unflagged", dd, &filter, all);
    filter.flags = 6;
    enumerate("modes.sized", dd, &filter, all);
    filter.width = 801;
    enumerate("modes.absent", dd, &filter, all);
    filter.flags = 0;
    filter.size = 108;
    enumerate("modes.short", dd, &filter, all);
    line("release", dd->vtbl->release(dd));
    put("ddvideo: exit\r\n");
    ExitProcess(42);
}
