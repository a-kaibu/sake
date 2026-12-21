/*
 * DirectDraw 7 の EnumDisplayModes の旗: DDEDM_REFRESHRATES (1)・DDEDM_STANDARDVGAMODES (2)・両方 (3) を、記述の絞り込み無しで問う。
 * 体験版 4025deebff58 は起動で DDEDM_REFRESHRATES の列挙から画面の大きさを覚える。
 *
 * - "rate.<旗>": 答え。"rate.<旗>.count": 呼び返しの数。
 * - "rate.<旗>.<番号>": 幅・高さ・深さ・リフレッシュレート。
 * - "old.<版>.<旗>"・"old.<版>.<旗>.<番号>": 前の版 (1・2・4) の同じ問い。行の終わりは記述の大きさ。最初の 4 つだけを書く。
 * - "old.<版>.first": 前の版の旗 1 の最初の記述の全ての語。
 * - "now.<版>"・"now.<版>.words": 今のモードの GetDisplayMode の答えと、記述の縦横と行のバイト数の他の語 (今の画面の
 *   大きさは測るたびに変わりうる)。"now.<版>.tight": 行のバイト数が幅の 4 倍か。
 * - "rate.<旗>.first": 最初の記述の、縦横とリフレッシュレートと深さの他の語 (大きさ・旗・画素の形式・能力)。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *guid, void **device, const GUID *iid, void *outer);

#define MODES 128

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_DD4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID IID_DD2 = {0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_DD1 = {0x6c14db80, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static DDSURFACEDESC2 modes[MODES];
static DWORD count;
static DWORD context_wrong;

static HRESULT WINAPI seen(DDSURFACEDESC2 *desc, void *context) {
    if (context != &count) {
        context_wrong++;
    }
    if (count < MODES) {
        /* 前の版の記述は短いので、記述の大きさの分だけを写す。 */
        const BYTE *from = (const BYTE *)desc;
        BYTE *to = (BYTE *)&modes[count];
        DWORD length = desc->size < sizeof modes[0] ? desc->size : sizeof modes[0];
        DWORD i;
        for (i = 0; i < length; i++) {
            to[i] = from[i];
        }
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

static void now(DD *device, DWORD version, DWORD size) {
    static DDSURFACEDESC2 desc;
    HRESULT result;
    desc.size = size;
    result = device->vtbl->get_display_mode(device, &desc);
    put("now.");
    put_hex(version);
    line("", (DWORD)result);
    put("now.");
    put_hex(version);
    line(".tight", (DWORD)desc.pitch == desc.width * 4);
    desc.width = 0;
    desc.height = 0;
    desc.pitch = 0;
    put("now.");
    put_hex(version);
    words(".words", (const DWORD *)&desc, size / sizeof(DWORD));
}

static void ask_old(DD *latest, const GUID *iid, DWORD version, DWORD flags) {
    DD *device = NULL;
    HRESULT result;
    DWORD i;
    count = 0;
    if (latest->vtbl->query_interface(latest, iid, (void **)&device) != 0) {
        line("old.missing", version);
        return;
    }
    result = device->vtbl->enum_display_modes(device, flags, NULL, &count, seen);
    put("old.");
    put_hex(version);
    put(".");
    put_hex(flags);
    put("=");
    put_hex((DWORD)result);
    put(",");
    put_hex(count);
    put("\r\n");
    if (flags == 1) {
        put("old.");
        put_hex(version);
        words(".first", (const DWORD *)&modes[0], modes[0].size / sizeof(DWORD));
    }
    for (i = 0; i < count && i < 4; i++) {
        DWORD values[5];
        values[0] = modes[i].width;
        values[1] = modes[i].height;
        values[2] = modes[i].format.bit_count;
        values[3] = modes[i].refresh_rate;
        values[4] = modes[i].size;
        put("old.");
        put_hex(version);
        put(".");
        put_hex(flags);
        put(".");
        put_hex(i);
        words("", values, 5);
    }
    if (flags == 0) {
        now(device, version, version < 4 ? 0x6C : sizeof modes[0]);
    }
    device->vtbl->release(device);
}

void entry(void) {
    DD *device = NULL;
    DWORD flags;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddrate: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&device, &IID_DD7, NULL));
    line("cooperative", (DWORD)device->vtbl->set_cooperative_level(device, NULL, 8));
    now(device, 7, sizeof modes[0]);
    ask(device, 0);
    ask(device, 1);
    ask(device, 2);
    ask(device, 3);
    for (flags = 0; flags < 4; flags++) {
        ask_old(device, &IID_DD1, 1, flags);
        ask_old(device, &IID_DD2, 2, flags);
        ask_old(device, &IID_DD4, 4, flags);
    }
    line("context.wrong", context_wrong);
    line("release", device->vtbl->release(device));
    put("ddrate: end\r\n");
    ExitProcess(42);
}
