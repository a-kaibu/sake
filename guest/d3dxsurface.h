/*
 * D3DXLoadSurface* の系統に渡す自作の面 (GetDesc・LockRect・UnlockRect に答える) と、呼ばれた方法と書かれたバイトを書く道具。
 */
#ifndef SAKE_D3DXSURFACE_H
#define SAKE_D3DXSURFACE_H
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned char BYTE;
typedef struct {
    long left, top, right, bottom;
} RECT;

enum { A8R8G8B8 = 21, X8R8G8B8 = 22, R5G6B5 = 23, X1R5G5B5 = 24, A1R5G5B5 = 25, A4R4G4B4 = 26, R8G8B8 = 20, A8 = 28, L8 = 50, A8L8 = 51,
    X4R4G4B4 = 30, A8B8G8R8 = 32, X8B8G8R8 = 33, P8 = 41 };
enum { NONE = 1, POINT = 2, LINEAR = 3, TRIANGLE = 4, BOX = 5 };
#define DITHER 0x80000u
#define DEFAULT 0xFFFFFFFFu

static DWORD format_now, width_now, height_now, pitch_now, logging;
static BYTE bits[1024];

static void note(const char *name) {
    if (logging) {
        put(" ");
        put(name);
    }
}

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    (void)iid;
    note("QueryInterface");
    *found = self;
    return 0;
}

static DWORD WINAPI add_ref(void *self) {
    (void)self;
    note("AddRef");
    return 2;
}

static DWORD WINAPI release(void *self) {
    (void)self;
    note("Release");
    return 1;
}

static HRESULT WINAPI get_device(void *self, void **to) {
    (void)self;
    note("GetDevice");
    *to = NULL;
    return (HRESULT)0x8876086C;
}

static HRESULT WINAPI get_container(void *self, const void *iid, void **to) {
    (void)self;
    (void)iid;
    note("GetContainer");
    *to = NULL;
    return (HRESULT)0x80004002;
}

static HRESULT desc_refusal;

static HRESULT WINAPI get_desc(void *self, DWORD *to) {
    (void)self;
    note("GetDesc");
    if (desc_refusal) {
        return desc_refusal;
    }
    to[0] = format_now;
    to[1] = 1;
    to[2] = 0;
    to[3] = 2;
    to[4] = 0;
    to[5] = 0;
    to[6] = width_now;
    to[7] = height_now;
    return 0;
}

static DWORD bytes_of(DWORD format) {
    switch (format) {
    case A8R8G8B8:
    case X8R8G8B8:
    case A8B8G8R8:
    case X8B8G8R8:
        return 4;
    case R8G8B8:
        return 3;
    case A8:
    case L8:
    case P8:
        return 1;
    default:
        return 2;
    }
}

static HRESULT WINAPI lock_rect(void *self, DWORD *locked, const RECT *rect, DWORD flags) {
    (void)self;
    note("LockRect");
    if (logging) {
        if (rect) {
            put("(");
            put_hex((DWORD)rect->left);
            put(",");
            put_hex((DWORD)rect->top);
            put(",");
            put_hex((DWORD)rect->right);
            put(",");
            put_hex((DWORD)rect->bottom);
            put(")");
        }
        put("/");
        put_hex(flags);
    }
    locked[0] = pitch_now;
    locked[1] = (DWORD)(bits + (rect ? (DWORD)rect->top * pitch_now + (DWORD)rect->left * bytes_of(format_now) : 0));
    return 0;
}

static HRESULT WINAPI unlock_rect(void *self) {
    (void)self;
    note("UnlockRect");
    return 0;
}

static void *table[17];
static void **surface[1] = {table};

static void put_byte(BYTE value) {
    const char *digits = "0123456789abcdef";
    char text[3];
    text[0] = digits[value >> 4];
    text[1] = digits[value & 15];
    text[2] = 0;
    put(text);
}

static void surface_of(DWORD format, DWORD width, DWORD height) {
    DWORD i;
    format_now = format;
    width_now = width;
    height_now = height;
    pitch_now = width * bytes_of(format) + 4;
    for (i = 0; i < sizeof bits; i++) {
        bits[i] = 0xCD;
    }
}

/* 面の行ごとに、詰め物を除いたバイトを書く。 */
static void dump(void) {
    DWORD x, y;
    for (y = 0; y < height_now; y++) {
        put(" |");
        for (x = 0; x < width_now * bytes_of(format_now); x++) {
            put_byte(bits[y * pitch_now + x]);
        }
    }
    put("\r\n");
}

static void result(HRESULT hr) {
    put(" = ");
    put_hex((DWORD)hr);
    dump();
}

/* 自作の面の表を組む。 */
static void surface_setup(void) {
    table[0] = (void *)query;
    table[1] = (void *)add_ref;
    table[2] = (void *)release;
    table[3] = (void *)get_device;
    table[11] = (void *)get_container;
    table[12] = (void *)get_desc;
    table[13] = (void *)lock_rect;
    table[14] = (void *)unlock_rect;
}

#endif
