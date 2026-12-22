/*
 * パレットの残りの関数の縦断シナリオ (gdi32 の GetSystemPaletteEntries・GetSystemPaletteUse・SetSystemPaletteUse・
 * GetNearestColor・GetNearestPaletteIndex・AnimatePalette・ResizePalette)。画面は 32 ビット。
 *
 * GetNearestPaletteIndex は、項目の距離の付け方と同じ距離の選び方を決めるため、少ない項目のパレットと既定の
 * パレットへ、色の格子を引いて番号を全て書く。
 */
#include "answer.h"
#include "paint.h"

typedef void *HPALETTE;
IMPORT HPALETTE WINAPI CreatePalette(const void *palette);
IMPORT UINT WINAPI GetPaletteEntries(HPALETTE palette, UINT start, UINT count, void *entries);
IMPORT HPALETTE WINAPI SelectPalette(HDC dc, HPALETTE palette, BOOL background);
IMPORT UINT WINAPI GetSystemPaletteEntries(HDC dc, UINT start, UINT count, void *entries);
IMPORT UINT WINAPI GetSystemPaletteUse(HDC dc);
IMPORT UINT WINAPI SetSystemPaletteUse(HDC dc, UINT use);
IMPORT COLORREF WINAPI GetNearestColor(HDC dc, COLORREF color);
IMPORT UINT WINAPI GetNearestPaletteIndex(HPALETTE palette, COLORREF color);
IMPORT BOOL WINAPI AnimatePalette(HPALETTE palette, UINT start, UINT count, const void *entries);
IMPORT BOOL WINAPI ResizePalette(HPALETTE palette, UINT count);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT HPALETTE WINAPI CreateHalftonePalette(HDC dc);

static struct {
    WORD version;
    WORD count;
    DWORD entries[256];
} logical;
static DWORD got[260];

static HPALETTE of(const DWORD *entries, WORD count) {
    WORD i;
    logical.version = 0x300;
    logical.count = count;
    for (i = 0; i < count; i++) {
        logical.entries[i] = entries[i];
    }
    return CreatePalette(&logical);
}

/* 番号を 2 桁の 16 進で続けて書く。 */
static void grid(const char *name, HPALETTE palette, DWORD step) {
    static char text[1200];
    DWORD red;
    DWORD green;
    DWORD blue;
    put(name);
    put(":\r\n");
    for (red = 0; red < 256; red += step) {
        DWORD at = 0;
        for (green = 0; green < 256; green += step) {
            for (blue = 0; blue < 256; blue += step) {
                UINT index = GetNearestPaletteIndex(palette, RGB(red, green, blue));
                text[at++] = "0123456789abcdef"[(index >> 4) & 15];
                text[at++] = "0123456789abcdef"[index & 15];
            }
        }
        text[at++] = '\r';
        text[at++] = '\n';
        text[at] = 0;
        put(text);
    }
}

static void read_system(const char *name, HDC dc, UINT start, UINT count) {
    untouched(got, 260);
    ANSWER(name, GetSystemPaletteEntries(dc, start, count, got));
    words(" entries", got, count < 20 ? count + 1 : 21);
    if (count == 256) {
        DWORD sum = 0;
        DWORD i;
        for (i = 10; i < 246; i++) {
            sum |= got[i];
        }
        line(" middle", sum);
        words(" last", got + 240, 17);
    }
}

static void animate(const char *name, HPALETTE palette, UINT start, UINT count) {
    static const DWORD fresh[] = {0x00010101u, 0x01020202u, 0x02030303u, 0x04040404u, 0x05050505u};
    ANSWER(name, AnimatePalette(palette, start, count, fresh));
    untouched(got, 8);
    GetPaletteEntries(palette, 0, 6, got);
    words(" entries", got, 7);
}

static void nearest(const char *name, HDC dc) {
    static const COLORREF asked[] = {0, 0x00FFFFFFu, 0x00123456u, 0x7F123456u, 0xFF123456u, 0x01000003u, 0x01000030u, 0x02123456u, 0x02FF0001u, 0x03123456u, 0x10FF0003u, 0x00808080u, 0x007F7F7Fu, 0x00C0C0C0u, 0x00FFFF00u, 0x00FEFFFFu, 0x01000013u, 0x01010003u, 0x10FF0001u};
    DWORD i;
    put(name);
    put(":\r\n");
    for (i = 0; i < sizeof asked / sizeof asked[0]; i++) {
        put_hex(asked[i]);
        ANSWER(" nearest", GetNearestColor(dc, asked[i]));
    }
}

/* 上の 8 ビットの全ての値のうち、下の 24 ビットが low の色の答えが black と違うものを書く。 */
static void kinds(const char *name, HDC dc, HPALETTE palette, DWORD low, DWORD black) {
    DWORD kind;
    put(name);
    put(":");
    for (kind = 0; kind < 256; kind++) {
        COLORREF color = kind << 24 | low;
        DWORD answer = dc != NULL ? GetNearestColor(dc, color) : GetNearestPaletteIndex(palette, color);
        if (answer != black) {
            put(" ");
            put_hex(kind);
            put("=");
            put_hex(answer);
        }
    }
    put("\r\n");
}

static void deep(HDC memory, BITMAPINFO256 *info, const char *name, WORD bits) {
    LPVOID pixels = NULL;
    HGDIOBJ previous;
    HBITMAP bitmap;
    info->header.bit_count = bits;
    bitmap = CreateDIBSection(NULL, info, 0, &pixels, NULL, 0);
    previous = SelectObject(memory, bitmap);
    nearest(name, memory);
    SelectObject(memory, previous);
    DeleteObject(bitmap);
}

void entry(void) {
    static const DWORD mixed[] = {0x00000000u, 0x01FF0000u, 0x0200FF00u, 0x040000FFu, 0x00808080u, 0x01404040u};
    static const DWORD even[] = {0x00000000u, 0x00200000u, 0x00002000u, 0x00000020u, 0x00202020u, 0x00400000u, 0x00004000u, 0x00000040u, 0x00000000u};
    static const DWORD flagged[] = {0x02000001u, 0x01101010u, 0x00F0F0F0u, 0x04101010u};
    static BITMAPINFO256 info;
    LPVOID bits = NULL;
    HDC screen;
    HDC memory;
    HPALETTE palette;
    HPALETTE standard;
    HPALETTE old;
    HBITMAP bitmap;
    HGDIOBJ previous;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    standard = (HPALETTE)GetStockObject(15);

    ANSWER("use.screen", GetSystemPaletteUse(screen));
    ANSWER("use.memory", GetSystemPaletteUse(memory));
    ANSWER("use.null", GetSystemPaletteUse(NULL));
    ANSWER("use.set1", SetSystemPaletteUse(screen, 1));
    ANSWER("use.set2", SetSystemPaletteUse(screen, 2));
    ANSWER("use.set3", SetSystemPaletteUse(screen, 3));
    ANSWER("use.set0", SetSystemPaletteUse(screen, 0));
    ANSWER("use.set4", SetSystemPaletteUse(screen, 4));
    ANSWER("use.after", GetSystemPaletteUse(screen));
    ANSWER("use.setmemory", SetSystemPaletteUse(memory, 1));
    ANSWER("use.setnull", SetSystemPaletteUse(NULL, 1));

    read_system("system.all", screen, 0, 256);
    read_system("system.few", screen, 0, 4);
    read_system("system.past", screen, 254, 4);
    read_system("system.outside", screen, 256, 1);
    read_system("system.zero", screen, 0, 0);
    read_system("system.memory", memory, 0, 4);
    read_system("system.null", NULL, 0, 4);
    ANSWER("system.count", GetSystemPaletteEntries(screen, 0, 0, NULL));
    ANSWER("system.count256", GetSystemPaletteEntries(screen, 0, 256, NULL));
    ANSWER("system.count.memory", GetSystemPaletteEntries(memory, 0, 0, NULL));

    nearest("nearest.screen", screen);
    nearest("nearest.memory", memory);
    kinds("nearest.kinds", screen, NULL, 0x000000FFu, 0);
    kinds("nearest.kinds.blue", screen, NULL, 0x00FF0003u, 0);
    nearest("nearest.null", NULL);
    bitmap = CreateBitmap(8, 1, 1, 1, NULL);
    previous = SelectObject(memory, bitmap);
    nearest("nearest.mono", memory);
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    info.header.size = 40;
    info.header.width = 4;
    info.header.height = 1;
    info.header.planes = 1;
    info.header.bit_count = 32;
    bitmap = CreateDIBSection(NULL, &info, 0, &bits, NULL, 0);
    SelectObject(memory, bitmap);
    nearest("nearest.dib32", memory);
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    info.header.bit_count = 16;
    bitmap = CreateDIBSection(NULL, &info, 0, &bits, NULL, 0);
    SelectObject(memory, bitmap);
    nearest("nearest.dib16", memory);
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    info.header.bit_count = 8;
    for (i = 0; i < 256; i++) {
        info.colors[i].red = (BYTE)(i * 7);
        info.colors[i].green = (BYTE)(i * 3);
        info.colors[i].blue = (BYTE)(255 - i);
    }
    bitmap = CreateDIBSection(NULL, &info, 0, &bits, NULL, 0);
    SelectObject(memory, bitmap);
    nearest("nearest.dib8", memory);
    kinds("nearest.dib8.kinds", memory, NULL, 0x00000003u, GetNearestColor(memory, 0));
    kinds("nearest.dib8.kinds.blue", memory, NULL, 0x00FF0003u, GetNearestColor(memory, 0));
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    deep(memory, &info, "nearest.dib24", 24);
    deep(memory, &info, "nearest.dib4", 4);
    deep(memory, &info, "nearest.dib1", 1);

    palette = of(mixed, 6);
    old = SelectPalette(memory, palette, FALSE);
    nearest("nearest.palette", memory);
    SelectPalette(memory, old, FALSE);
    info.header.bit_count = 32;
    bitmap = CreateDIBSection(NULL, &info, 0, &bits, NULL, 0);
    previous = SelectObject(memory, bitmap);
    old = SelectPalette(memory, palette, FALSE);
    nearest("nearest.dib32.palette", memory);
    SelectPalette(memory, old, FALSE);
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    ANSWER("index.black", GetNearestPaletteIndex(palette, 0));
    ANSWER("index.high", GetNearestPaletteIndex(palette, 0xFF0000FFu));
    ANSWER("index.paletteindex", GetNearestPaletteIndex(palette, 0x01000002u));
    ANSWER("index.paletteindex.outside", GetNearestPaletteIndex(palette, 0x01000099u));
    ANSWER("index.palettergb", GetNearestPaletteIndex(palette, 0x020000FFu));
    ANSWER("index.rgb", GetNearestPaletteIndex(palette, 0x000000FFu));
    ANSWER("index.dibindex", GetNearestPaletteIndex(palette, 0x10FF0003u));
    ANSWER("index.dibindex.outside", GetNearestPaletteIndex(palette, 0x10FF0099u));
    ANSWER("index.kind3", GetNearestPaletteIndex(palette, 0x030000FFu));
    ANSWER("index.kind10", GetNearestPaletteIndex(palette, 0x100000FFu));
    ANSWER("index.dc", GetNearestPaletteIndex((HPALETTE)memory, 0));
    kinds("index.kinds", NULL, palette, 0x000000FFu, 0);
    kinds("index.kinds.blue", NULL, palette, 0x00FF0003u, 0);
    ANSWER("index.null", GetNearestPaletteIndex(NULL, 0));
    ANSWER("index.notpalette", GetNearestPaletteIndex((HPALETTE)GetStockObject(0), 0));
    grid("grid.mixed", palette, 0x33);
    animate("animate.all", palette, 0, 5);
    animate("animate.past", palette, 5, 3);
    animate("animate.outside", palette, 6, 1);
    animate("animate.zero", palette, 0, 0);
    ANSWER("animate.null", AnimatePalette(NULL, 0, 1, mixed));
    ANSWER("animate.standard", AnimatePalette(standard, 0, 1, mixed));
    ANSWER("resize.more", ResizePalette(palette, 9));
    untouched(got, 12);
    ANSWER("resize.more.read", GetPaletteEntries(palette, 0, 11, got));
    words(" entries", got, 12);
    ANSWER("resize.less", ResizePalette(palette, 2));
    untouched(got, 4);
    ANSWER("resize.less.read", GetPaletteEntries(palette, 0, 3, got));
    words(" entries", got, 4);
    ANSWER("resize.zero", ResizePalette(palette, 0));
    ANSWER("resize.zero.count", GetPaletteEntries(palette, 0, 0, NULL));
    ANSWER("resize.1024", ResizePalette(palette, 1024));
    ANSWER("resize.1025", ResizePalette(palette, 1025));
    ANSWER("resize.count", GetPaletteEntries(palette, 0, 0, NULL));
    ANSWER("resize.brush", ResizePalette((HPALETTE)GetStockObject(0), 4));
    ANSWER("animate.brush", AnimatePalette((HPALETTE)GetStockObject(0), 0, 1, mixed));
    ANSWER("resize.null", ResizePalette(NULL, 4));
    ANSWER("resize.standard", ResizePalette(standard, 4));
    DeleteObject(palette);
    ANSWER("index.deleted", GetNearestPaletteIndex(palette, 0));
    ANSWER("animate.deleted", AnimatePalette(palette, 0, 1, mixed));
    ANSWER("resize.deleted", ResizePalette(palette, 4));

    palette = of(even, 9);
    grid("grid.even", palette, 0x11);
    DeleteObject(palette);
    palette = of(flagged, 4);
    grid("grid.flagged", palette, 0x33);
    DeleteObject(palette);
    grid("grid.standard", standard, 0x11);
    palette = CreateHalftonePalette(NULL);
    grid("grid.halftone", palette, 0x11);
    DeleteObject(palette);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    ExitProcess(42);
}
