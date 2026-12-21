/*
 * DirectDraw 7 の EnumDisplayModes の旗: DDEDM_REFRESHRATES (1)・DDEDM_STANDARDVGAMODES (2)・両方 (3) を、記述の絞り込み無しで問う。
 * 体験版 4025deebff58 は起動で DDEDM_REFRESHRATES の列挙から画面の大きさを覚える。
 *
 * - "rate.<旗>": 答え。"rate.<旗>.count": 呼び返しの数。
 * - "rate.<旗>.<番号>": 幅・高さ・深さ・リフレッシュレート。
 * - "rate.<旗>.first": 最初の記述の、縦横とリフレッシュレートと深さの他の語 (大きさ・旗・画素の形式・能力)。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *guid, void **device, const GUID *iid, void *outer);

#define MODES 128

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static DDSURFACEDESC2 modes[MODES];
static DWORD count;
static DWORD context_wrong;

static HRESULT WINAPI seen(DDSURFACEDESC2 *desc, void *context) {
    if (context != &count) {
        context_wrong++;
    }
    if (count < MODES) {
        modes[count] = *desc;
    }
    count++;
    return 1;
}

static void words(const char *name, const DWORD *values, DWORD length) {
    DWORD i;
    put(name);
    for (i = 0; i < length; i++) {
        put(i == 0 ? "=" : ",");
        put_hex(values[i]);
    }
    put("\r\n");
}

static void ask(DD *device, DWORD flags) {
    HRESULT result;
    DWORD i;
    count = 0;
    result = device->vtbl->enum_display_modes(device, flags, NULL, &count, seen);
    put("rate.");
    put_hex(flags);
    line("", (DWORD)result);
    put("rate.");
    put_hex(flags);
    line(".count", count);
    for (i = 0; i < count && i < MODES; i++) {
        DWORD values[4];
        values[0] = modes[i].width;
        values[1] = modes[i].height;
        values[2] = modes[i].format.bit_count;
        values[3] = modes[i].refresh_rate;
        put("rate.");
        put_hex(flags);
        put(".");
        put_hex(i);
        words("", values, 4);
    }
    modes[0].width = 0;
    modes[0].height = 0;
    modes[0].refresh_rate = 0;
    put("rate.");
    put_hex(flags);
    words(".first", (const DWORD *)&modes[0], sizeof modes[0] / sizeof(DWORD));
}

void entry(void) {
    DD *device = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddrate: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&device, &IID_DD7, NULL));
    line("cooperative", (DWORD)device->vtbl->set_cooperative_level(device, NULL, 8));
    ask(device, 0);
    ask(device, 1);
    ask(device, 2);
    ask(device, 3);
    line("context.wrong", context_wrong);
    line("release", device->vtbl->release(device));
    put("ddrate: end\r\n");
    ExitProcess(42);
}
