/*
 * 資源の像からのアイコンとカーソル (user32 の CreateIconFromResource・CreateIconFromResourceEx) と、LoadCursorFromFileW。
 * ハンドルの数値は書かず、NULL かどうかと、32 ビット版では GetIconInfo の答えも書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HICON WINAPI CreateIconFromResource(const unsigned char *bits, DWORD size, BOOL icon, DWORD version);
IMPORT HICON WINAPI CreateIconFromResourceEx(const unsigned char *bits, DWORD size, BOOL icon, DWORD version, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI GetIconInfo(HICON icon, void *info);
IMPORT int WINAPI GetObjectA(void *object, int size, void *out);
IMPORT LONG WINAPI GetBitmapBits(void *bitmap, LONG size, void *out);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT HANDLE WINAPI LoadCursorFromFileW(const unsigned short *name);
IMPORT BOOL WINAPI DeleteFileW(const unsigned short *name);

#define MARK 1234u

typedef struct {
    BOOL icon;
    DWORD x, y;
    void *mask, *color;
} Info;

typedef struct {
    LONG type, width, height, width_bytes;
    unsigned short planes, bits_pixel;
    void *bits;
} Bitmap;

/* 一番大きい像は 64x64 の 24 ビット。 */
static unsigned char image[0x4000];
static unsigned char pixels[0x4000];

static void word(DWORD at, DWORD value) {
    image[at] = (unsigned char)value;
    image[at + 1] = (unsigned char)(value >> 8);
}

static void dword(DWORD at, DWORD value) {
    word(at, value);
    word(at + 2, value >> 16);
}

/* at から、width x width の画素あたり bits ビットの DIB (XOR と AND の面)。戻り値は大きさ。 */
static DWORD build(DWORD at, DWORD width, DWORD bits) {
    DWORD colors = bits <= 8 ? 1u << bits : 0;
    DWORD xor_row = ((width * bits + 31) / 32) * 4;
    DWORD and_row = ((width + 31) / 32) * 4;
    DWORD table = at + 40;
    DWORD body = table + colors * 4;
    DWORD i;
    for (i = 0; i < sizeof image; i++) {
        image[i] = 0;
    }
    dword(at, 40);
    dword(at + 4, width);
    dword(at + 8, width * 2);
    word(at + 12, 1);
    word(at + 14, bits);
    for (i = 0; i < colors; i++) {
        dword(table + i * 4, bits == 1 ? (i ? 0xFFFFFFu : 0) : (i * 0x10305u) & 0xFFFFFFu);
    }
    for (i = 0; i < xor_row * width; i++) {
        image[body + i] = (unsigned char)(i * 7 + 1);
    }
    for (i = 0; i < and_row * width; i++) {
        image[body + xor_row * width + i] = (unsigned char)(i * 5);
    }
    return body + xor_row * width + and_row * width - at;
}

#ifndef __x86_64__
static void plane(const char *name, void *bitmap) {
    Bitmap shape;
    DWORD i, sum = 0;
    LONG got;
    if (bitmap == 0) {
        line(name, 0);
        return;
    }
    GetObjectA(bitmap, sizeof shape, &shape);
    put(name);
    line(".w", (DWORD)shape.width);
    put(name);
    line(".h", (DWORD)shape.height);
    put(name);
    line(".bpp", shape.bits_pixel);
    got = GetBitmapBits(bitmap, sizeof pixels, pixels);
    for (i = 0; i < (DWORD)got; i++) {
        sum = sum * 31 + pixels[i];
    }
    put(name);
    line(".sum", sum);
}

static void described(HICON icon) {
    Info info;
    if (!GetIconInfo(icon, &info)) {
        line("info", GetLastError());
    } else {
        line("icon", (DWORD)info.icon);
        line("x", info.x);
        line("y", info.y);
        plane("mask", info.mask);
        plane("color", info.color);
    }
}
#endif

static void made(const char *name, HICON icon) {
    DWORD error = GetLastError();
    put("[");
    put(name);
    put("]\r\n");
    line("handle", icon != 0);
    line("error", error);
    if (icon == 0) {
        return;
    }
#ifndef __x86_64__
    described(icon);
#endif
    line("destroyed", (DWORD)DestroyIcon(icon));
}

#ifndef __x86_64__
/* 色の面の上の 2 行と、左の列の画素。 */
static void dump(const char *name, DWORD size, DWORD to) {
    HICON icon = CreateIconFromResourceEx(image, size, 1, 0x30000, (int)to, (int)to, 0);
    Info info;
    DWORD i;
    put("[");
    put(name);
    put("]\r\n");
    GetIconInfo(icon, &info);
    GetBitmapBits(info.color, sizeof pixels, pixels);
    for (i = 0; i < to * 2; i++) {
        line("row", *(DWORD *)(pixels + i * 4));
    }
    for (i = 0; i < to; i++) {
        line("column", *(DWORD *)(pixels + i * to * 4));
    }
    DestroyIcon(icon);
}
#endif

static void from(const char *name, DWORD size, BOOL icon, DWORD version) {
    SetLastError(MARK);
    made(name, CreateIconFromResource(image, size, icon, version));
}

static void ex(const char *name, DWORD size, BOOL icon, int cx, int cy, UINT flags) {
    SetLastError(MARK);
    made(name, CreateIconFromResourceEx(image, size, icon, 0x30000, cx, cy, flags));
}

void entry(void) {
    DWORD n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    n = build(0, 32, 1);
    from("mono", n, 1, 0x30000);
    from("mono_old", n, 1, 0x20000);
    from("mono_v1", n, 1, 0x10000);
    from("mono_v4", n, 1, 0x40000);
    from("mono_long", n + 16, 1, 0x30000);
    ex("ex_zero", n, 1, 0, 0, 0);
    ex("ex_32", n, 1, 32, 32, 0);
    ex("ex_16", n, 1, 16, 16, 0);
    ex("ex_default", n, 1, 0, 0, 0x40);
    ex("ex_shared", n, 1, 0, 0, 0x8000);
    n = build(0, 32, 4);
    from("indexed4", n, 1, 0x30000);
    n = build(0, 32, 8);
    from("indexed8", n, 1, 0x30000);
    n = build(0, 32, 24);
    from("rgb24", n, 1, 0x30000);
    n = build(0, 32, 32);
    from("rgb32", n, 1, 0x30000);
    n = build(0, 16, 8);
    from("small", n, 1, 0x30000);
    n = build(0, 48, 8);
    from("large", n, 1, 0x30000);
    n = build(4, 32, 8);
    word(0, 3);
    word(2, 5);
    from("cursor", n + 4, 0, 0x30000);
    ex("cursor_ex", n + 4, 0, 0, 0, 0);
    n = build(0, 32, 1);
    dword(0, 41);
    from("bad_header", n, 1, 0x30000);
    n = build(0, 32, 1);
    from("header_only", 40, 1, 0x30000);
    from("short", 3, 1, 0x30000);
    from("empty", 0, 1, 0x30000);
    {
        /* 元の大きさと求める大きさを変えた拡大と縮小。 */
        static const struct {
            const char *name;
            DWORD from, to, bits;
        } sizes[] = {
            {"s16_32_1", 16, 32, 1},  {"s48_32_1", 48, 32, 1},  {"s64_32_1", 64, 32, 1},  {"s32_48_1", 32, 48, 1},
            {"s32_20_1", 32, 20, 1},  {"s20_32_1", 20, 32, 1},  {"s32_16_8", 32, 16, 8},  {"s32_48_8", 32, 48, 8},
            {"s32_20_8", 32, 20, 8},  {"s20_32_8", 20, 32, 8},  {"s64_24_8", 64, 24, 8},  {"s16_32_32", 16, 32, 32},
            {"s48_32_32", 48, 32, 32}, {"s32_20_32", 32, 20, 32}, {"s32_48_24", 32, 48, 24}, {"s32_20_4", 32, 20, 4},
        };
        DWORD i;
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            n = build(0, sizes[i].from, sizes[i].bits);
            ex(sizes[i].name, n, 1, (int)sizes[i].to, (int)sizes[i].to, 0);
        }
#ifndef __x86_64__
        n = build(0, 32, 8);
        dump("d32_48_8", n, 48);
        n = build(0, 32, 24);
        dump("d32_48_24", n, 48);
#endif
        n = build(0, 16, 1);
        from("small_mono", n, 1, 0x30000);
        n = build(0, 32, 8);
        ex("ex_32_20x40", n, 1, 20, 40, 0);
        ex("ex_monochrome", n, 1, 0, 0, 1);
        n = build(4, 32, 8);
        word(0, 10);
        word(2, 20);
        ex("cursor_16", n + 4, 0, 16, 16, 0);
        n = build(4, 48, 1);
        word(0, 10);
        word(2, 41);
        from("cursor_48", n + 4, 0, 0x30000);
    }
#ifndef __x86_64__
    {
        static const unsigned short missing[] = {'n', 'o', '_', 's', 'u', 'c', 'h', '.', 'c', 'u', 'r', 0};
        static const unsigned short path[] = {'s', 'a', 'k', 'e', '_', 0x3042, '.', 'c', 'u', 'r', 0};
        HANDLE file;
        DWORD size, written = 0;
        SetLastError(MARK);
        made("file_missing", (HICON)LoadCursorFromFileW(missing));
        size = build(22, 32, 8);
        word(2, 2);
        word(4, 1);
        image[6] = 32;
        image[7] = 32;
        word(10, 3);
        word(12, 5);
        dword(14, size);
        dword(18, 22);
        file = CreateFileW(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
        WriteFile(file, image, 22 + size, &written, NULL);
        CloseHandle(file);
        SetLastError(MARK);
        made("file_wide", (HICON)LoadCursorFromFileW(path));
        DeleteFileW(path);
    }
#endif
    ExitProcess(42);
}
