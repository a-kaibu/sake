/*
 * 装置と装置の文脈に尋ねる値。形式と精度の対応、描画の制御の書き込み、優先度、色付き文字の蓄えの大きさ、元の DXGI の装置。
 */
#include "d2ddevice.h"

#define DEVICE_GET_RENDERING_PRIORITY 9
#define DEVICE_SET_RENDERING_PRIORITY 10
#define DEVICE_GET_DXGI_DEVICE 14
#define DEVICE_SET_GLYPH_MEMORY 17
#define DEVICE_GET_GLYPH_MEMORY 18

typedef unsigned long long(WINAPI *CALL_LONG)(void *self);

static void *context, *device;

/* 対応すると答える番号を、続く範囲にまとめて書く。 */
static void supported(const char *name, DWORD slot, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        DWORD answer = SLOT(CALL1, context, slot)(context, i);
        if (answer != 0) {
            put(" ");
            put_hex(i);
            if (answer != 1) {
                put("=");
                put_hex(answer);
            }
        }
    }
    put("\r\n");
    line("  wide", SLOT(CALL1, context, slot)(context, 0x7FFFFFFFu));
}

static void controls(const char *name, DWORD precision, DWORD width, DWORD height) {
    DWORD asked[3], got[4];
    asked[0] = precision;
    asked[1] = width;
    asked[2] = height;
    SLOT(CALL1, context, CONTEXT_SET_RENDERING_CONTROLS)(context, (DWORD)asked);
    put(name);
    put("\r\n");
    fill(got, 4);
    SLOT(CALL1, context, CONTEXT_GET_RENDERING_CONTROLS)(context, (DWORD)got);
    words("  controls", got, 4);
    begin(context);
    line("  end", end(context));
}

static void rendering(void) {
    controls("float16", 3, 100, 200);
    controls("zero", 0, 0, 0);
    controls("one", 1, 1, 1);
    controls("unknown", 0, 512, 512);
    controls("precision7", 7, 512, 512);
    controls("large", 2, 0x10000, 0x10000);
    controls("float32", 5, 512, 512);
    controls("no width", 1, 0, 5);
    controls("no height", 1, 5, 0);
    controls("precision6", 6, 8, 8);
}

static void priorities(void) {
    DWORD i;
    static const DWORD asked[] = {0, 1, 2, 7, 0xFFFFFFFFu};
    line("priority", SLOT(CALL0, device, DEVICE_GET_RENDERING_PRIORITY)(device));
    for (i = 0; i < sizeof asked / sizeof asked[0]; i++) {
        SLOT(CALL1, device, DEVICE_SET_RENDERING_PRIORITY)(device, asked[i]);
        line("  set", asked[i]);
        line("  priority", SLOT(CALL0, device, DEVICE_GET_RENDERING_PRIORITY)(device));
    }
}

/* 上限は 64 ビットの数。 */
static void glyph_memory(const char *name) {
    unsigned long long bytes = SLOT(CALL_LONG, device, DEVICE_GET_GLYPH_MEMORY)(device);
    put(name);
    put(" ");
    put_hex((DWORD)(bytes >> 32));
    put(" ");
    put_hex((DWORD)bytes);
    put("\r\n");
}

static void memory(void) {
    static const DWORD asked[][2] = {{0, 0}, {1000, 0}, {0xFFFFFFFFu, 0}, {0, 1}};
    DWORD i;
    glyph_memory("glyph memory");
    for (i = 0; i < sizeof asked / sizeof asked[0]; i++) {
        SLOT(CALL2, device, DEVICE_SET_GLYPH_MEMORY)(device, asked[i][0], asked[i][1]);
        glyph_memory("  glyph memory");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dquery");
    device = device_new();
    context = context_new(device, 0);
    line("bare precision0", SLOT(CALL1, context, CONTEXT_IS_BUFFER_PRECISION_SUPPORTED)(context, 0));
    supported("format", CONTEXT_IS_DXGI_FORMAT_SUPPORTED, 200);
    supported("precision", CONTEXT_IS_BUFFER_PRECISION_SUPPORTED, 16);
    rendering();
    priorities();
    memory();
    part("dxgi device", device, DEVICE_GET_DXGI_DEVICE, dxgi);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dquery");
    ExitProcess(42);
}
