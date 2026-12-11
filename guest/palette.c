/*
 * 論理パレットの縦断シナリオ (gdi32 の CreatePalette・GetPaletteEntries・GetObjectA・SelectPalette・RealizePalette・
 * DeleteObject)。吉里吉里2 (VCL の CreateSystemPalette) は 16 色の LOGPALETTE (版 0x300) から作る。
 *
 * - 16 色のパレット (peFlags に 0・PC_RESERVED・PC_EXPLICIT・PC_NOCOLLAPSE・他の値を混ぜる) を作り、全ての項目、
 *   数だけ (NULL)、範囲の端と外、GetObjectA (大きさ 0・2・4、NULL) を読む。
 * - 版の違う LOGPALETTE、項目 0 個・1 個・1024 個・1025 個、NULL。
 * - 標準のパレット (DEFAULT_PALETTE) の項目の数と全ての項目。
 * - 画面の DC とメモリ DC への SelectPalette (前のパレット) と RealizePalette、元へ戻す。
 * - DeleteObject (選んでいないもの、二度目)。
 *
 * 各行の前に最後のエラーを 1234 にし、値と最後のエラーを書く。
 */
#include "out.h"
#include "paint.h"

typedef void *HPALETTE;
IMPORT HPALETTE WINAPI CreatePalette(const void *palette);
IMPORT UINT WINAPI GetPaletteEntries(HPALETTE palette, UINT start, UINT count, void *entries);
IMPORT HPALETTE WINAPI SelectPalette(HDC dc, HPALETTE palette, BOOL background);
IMPORT UINT WINAPI RealizePalette(HDC dc);
IMPORT HPALETTE WINAPI CreateHalftonePalette(HDC dc);

#define MARK 1234u
#define DEFAULT_PALETTE 15

static struct {
    unsigned short version;
    unsigned short count;
    DWORD entries[1025];
} logical;

static DWORD got[1100];

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void entries(const char *name, UINT count) {
    UINT i;
    put(name);
    put(":");
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(got[i]);
    }
    put("\r\n");
}

static HPALETTE made(const char *name, unsigned short version, unsigned short count) {
    HPALETTE palette;
    SetLastError(MARK);
    logical.version = version;
    logical.count = count;
    palette = CreatePalette(&logical);
    result(name, palette != NULL);
    return palette;
}

static void read_entries(const char *name, HPALETTE palette, UINT start, UINT count) {
    UINT i;
    for (i = 0; i < 1100; i++) {
        got[i] = 0xEEEEEEEEu;
    }
    SetLastError(MARK);
    result(name, GetPaletteEntries(palette, start, count, got));
    entries(name, count < 20 ? count + 1 : 21);
}

static void object(const char *name, HPALETTE palette, int size) {
    unsigned char buffer[8];
    int i;
    for (i = 0; i < 8; i++) {
        buffer[i] = 0xEE;
    }
    SetLastError(MARK);
    result(name, (DWORD)GetObjectA(palette, size, buffer));
    line("  bytes", (DWORD)buffer[0] | (DWORD)buffer[1] << 8 | (DWORD)buffer[2] << 16 | (DWORD)buffer[3] << 24);
}

static void select_realize(const char *name, HDC dc, HPALETTE palette, HPALETTE standard) {
    HPALETTE old;
    HPALETTE back;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    old = SelectPalette(dc, palette, FALSE);
    result("  select.old_is_default", old == standard);
    SetLastError(MARK);
    result("  realize", RealizePalette(dc));
    SetLastError(MARK);
    back = SelectPalette(dc, old, TRUE);
    result("  back_is_ours", back == palette);
    SetLastError(MARK);
    result("  realize.default", RealizePalette(dc));
}

void entry(void) {
    HPALETTE palette;
    HPALETTE other;
    HPALETTE standard;
    HDC screen;
    HDC memory;
    UINT i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 1025; i++) {
        DWORD flags = (i % 5 == 0) ? 0u : (i % 5 == 1) ? 1u : (i % 5 == 2) ? 2u : (i % 5 == 3) ? 4u : 0x80u;
        logical.entries[i] = (i * 0x00030507u & 0x00FFFFFFu) | flags << 24;
    }
    palette = made("create.16", 0x300, 16);
    SetLastError(MARK);
    result("count", GetPaletteEntries(palette, 0, 0, NULL));
    SetLastError(MARK);
    result("count.nonzero_null", GetPaletteEntries(palette, 0, 16, NULL));
    read_entries("all", palette, 0, 16);
    read_entries("more", palette, 0, 20);
    read_entries("tail", palette, 12, 8);
    read_entries("last", palette, 15, 1);
    read_entries("past", palette, 16, 1);
    read_entries("zero", palette, 3, 0);
    object("object.2", palette, 2);
    object("object.4", palette, 4);
    object("object.1", palette, 1);
    object("object.0", palette, 0);
    SetLastError(MARK);
    result("object.null", (DWORD)GetObjectA(palette, 2, NULL));

    other = made("create.version0", 0, 16);
    SetLastError(MARK);
    result("delete.version0", DeleteObject(other));
    other = made("create.version200", 0x200, 16);
    SetLastError(MARK);
    result("delete.version200", DeleteObject(other));
    other = made("create.zero", 0x300, 0);
    SetLastError(MARK);
    result("delete.zero", DeleteObject(other));
    other = made("create.one", 0x300, 1);
    read_entries("one", other, 0, 2);
    SetLastError(MARK);
    result("delete.one", DeleteObject(other));
    other = made("create.1024", 0x300, 1024);
    SetLastError(MARK);
    result("count.1024", GetPaletteEntries(other, 0, 0, NULL));
    read_entries("tail.1024", other, 1020, 4);
    SetLastError(MARK);
    result("delete.1024", DeleteObject(other));
    other = made("create.1025", 0x300, 1025);
    SetLastError(MARK);
    result("delete.1025", DeleteObject(other));
    SetLastError(MARK);
    result("create.null", CreatePalette(NULL) != NULL);

    standard = GetStockObject(DEFAULT_PALETTE);
    SetLastError(MARK);
    result("default.count", GetPaletteEntries(standard, 0, 0, NULL));
    read_entries("default", standard, 0, 20);
    object("default.object", standard, 2);

    screen = GetDC(NULL);
    select_realize("screen", screen, palette, standard);
    memory = CreateCompatibleDC(NULL);
    select_realize("memory", memory, palette, standard);
    line("delete.dc", (DWORD)DeleteDC(memory));
    line("release", (DWORD)ReleaseDC(NULL, screen));

    {
        HPALETTE halftone;
        HDC refdc = CreateCompatibleDC(NULL);
        SetLastError(MARK);
        halftone = CreateHalftonePalette(refdc);
        result("halftone.create", halftone != NULL);
        SetLastError(MARK);
        result("halftone.count", GetPaletteEntries(halftone, 0, 0, NULL));
        read_entries("halftone.head", halftone, 0, 12);
        read_entries("halftone.tail", halftone, 244, 12);
        object("halftone.object", halftone, 2);
        SetLastError(MARK);
        result("halftone.delete", DeleteObject(halftone));
        SetLastError(MARK);
        result("halftone.null", CreateHalftonePalette(NULL) != NULL);
        line("halftone.deletedc", (DWORD)DeleteDC(refdc));
    }

    SetLastError(MARK);
    result("delete", DeleteObject(palette));
    SetLastError(MARK);
    result("delete.again", DeleteObject(palette));
    SetLastError(MARK);
    result("entries.deleted", GetPaletteEntries(palette, 0, 0, NULL));
    SetLastError(MARK);
    result("delete.default", DeleteObject(standard));
    SetLastError(MARK);
    result("default.count.after", GetPaletteEntries(standard, 0, 0, NULL));
    put("palette: exit\r\n");
    ExitProcess(42);
}
