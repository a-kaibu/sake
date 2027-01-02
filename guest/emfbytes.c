/*
 * バイト列から作る拡張メタファイルと、その説明・パレット・写し (gdi32)。SetEnhMetaFileBits・GetEnhMetaFileDescriptionA/W・
 * GetEnhMetaFilePaletteEntries・CopyEnhMetaFileA/W・CopyMetaFileW。
 */
#include "gdi.h"
#include "out.h"

IMPORT HANDLE WINAPI SetEnhMetaFileBits(UINT size, const void *bits);
IMPORT UINT WINAPI GetEnhMetaFileBits(HANDLE file, UINT size, void *bits);
IMPORT UINT WINAPI GetEnhMetaFileDescriptionA(HANDLE file, UINT count, char *text);
IMPORT UINT WINAPI GetEnhMetaFileDescriptionW(HANDLE file, UINT count, WORD *text);
IMPORT UINT WINAPI GetEnhMetaFilePaletteEntries(HANDLE file, UINT count, DWORD *entries);
IMPORT HANDLE WINAPI CopyEnhMetaFileA(HANDLE file, const char *name);
IMPORT HANDLE WINAPI CopyEnhMetaFileW(HANDLE file, const WORD *name);
IMPORT HANDLE WINAPI CopyMetaFileW(HANDLE file, const WORD *name);
IMPORT HANDLE WINAPI SetMetaFileBitsEx(UINT size, const void *bits);
IMPORT UINT WINAPI GetMetaFileBitsEx(HANDLE file, UINT size, void *bits);
IMPORT BOOL WINAPI DeleteEnhMetaFile(HANDLE file);
IMPORT BOOL WINAPI DeleteMetaFile(HANDLE file);

#define MARK 1234u

static DWORD file[128];
static DWORD copy[128];
static DWORD used;

/* 説明 description (count 文字) とパレット palette (colors 色) を持つ、終わりの記録だけの EMF。 */
static void build(const WORD *description, DWORD count, const DWORD *palette, DWORD colors) {
    DWORD i;
    DWORD header = 108 + ((count * 2 + 3) & ~3u);
    DWORD eof = 20 + colors * 4;
    WORD *text = (WORD *)&file[27];
    DWORD *last = &file[header / 4];
    for (i = 0; i < 128; i++) {
        file[i] = 0;
    }
    file[0] = 1;
    file[1] = header;
    file[4] = 9;
    file[5] = 9;
    file[8] = 99;
    file[9] = 99;
    file[10] = 0x464D4520;
    file[11] = 0x10000;
    file[12] = header + eof;
    file[13] = 2;
    file[14] = 1;
    file[15] = count;
    file[16] = count != 0 ? 108 : 0;
    file[17] = colors;
    file[18] = 1920;
    file[19] = 1080;
    file[20] = 508;
    file[21] = 286;
    file[25] = 508000;
    file[26] = 286000;
    for (i = 0; i < count; i++) {
        text[i] = description[i];
    }
    last[0] = 14;
    last[1] = eof;
    last[2] = colors;
    last[3] = 16;
    for (i = 0; i < colors; i++) {
        last[4 + i] = palette[i];
    }
    last[4 + colors] = eof;
    used = header + eof;
}

static void units(const char *name, const void *data, UINT count, int wide) {
    UINT i;
    put(name);
    put("=");
    for (i = 0; i < count; i++) {
        put_hex(wide ? ((const WORD *)data)[i] : ((const BYTE *)data)[i]);
        put(",");
    }
    put("\r\n");
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* いまの file の先頭 size バイトから作り、作れたら大きさと中身の同じさを書いて消す。 */
static void made(const char *name, UINT size) {
    HANDLE meta;
    UINT got, i, same = 1;
    SetLastError(MARK);
    meta = SetEnhMetaFileBits(size, file);
    result(name, meta != NULL);
    if (meta == NULL) {
        return;
    }
    got = GetEnhMetaFileBits(meta, sizeof copy, copy);
    for (i = 0; i < got / 4; i++) {
        same &= copy[i] == file[i];
    }
    result(" bits", got);
    result(" same", same);
    DeleteEnhMetaFile(meta);
}

static void described(HANDLE meta) {
    static WORD wide[32];
    static char narrow[32];
    static const UINT counts[] = {0, 1, 3, 5, 9, 32};
    int c;
    UINT got, i;
    result("w.null", GetEnhMetaFileDescriptionW(meta, 0, NULL));
    result("a.null", GetEnhMetaFileDescriptionA(meta, 0, NULL));
    for (c = 0; c < 6; c++) {
        for (i = 0; i < 32; i++) {
            wide[i] = 0x2A2A;
            narrow[i] = 0x2A;
        }
        got = GetEnhMetaFileDescriptionW(meta, counts[c], wide);
        result("w", got);
        units(" units", wide, 12, 1);
        got = GetEnhMetaFileDescriptionA(meta, counts[c], narrow);
        result("a", got);
        units(" units", narrow, 12, 0);
    }
}

static void painted(HANDLE meta) {
    static DWORD entries[8];
    UINT counts[] = {0, 1, 3, 8};
    int c, i;
    result("pal.null", GetEnhMetaFilePaletteEntries(meta, 0, NULL));
    result("pal.null8", GetEnhMetaFilePaletteEntries(meta, 8, NULL));
    for (c = 0; c < 4; c++) {
        for (i = 0; i < 8; i++) {
            entries[i] = 0xCCCCCCCC;
        }
        result("pal", GetEnhMetaFilePaletteEntries(meta, counts[c], entries));
        for (i = 0; i < 4; i++) {
            line(" entry", entries[i]);
        }
    }
}

void entry(void) {
    static const WORD text[] = {'A', 'p', 'p', 0, 'P', 'i', 'c', 0x3042, 0, 0};
    static const DWORD palette[] = {0x00030201, 0x01060504, 0x00090807};
    static const BYTE windows[] = {1, 0, 9, 0, 0, 3, 12, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0};
    static DWORD back[16];
    HANDLE meta, other;
    UINT got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    build(text, 10, palette, 3);
    made("whole", used);
    made("longer", used + 16);
    made("shorter", used - 4);
    made("header only", 108);
    made("eighty", 80);
    made("zero", 0);
    SetLastError(MARK);
    file[10] = 0;
    made("signature", used);
    build(text, 10, palette, 3);
    file[0] = 2;
    made("type", used);
    build(text, 10, palette, 3);
    file[12] = used + 4;
    made("bytes more", used);
    build(text, 10, palette, 3);
    file[12] = used - 4;
    made("bytes less", used);
    build(text, 10, palette, 3);
    file[13] = 5;
    made("records", used);
    build(text, 10, palette, 3);
    file[1] = 88;
    made("small header", used);

    build(text, 10, palette, 3);
    SetLastError(MARK);
    meta = SetEnhMetaFileBits(used, file);
    described(meta);
    painted(meta);
    SetLastError(MARK);
    other = CopyEnhMetaFileA(meta, NULL);
    result("copy.a", other != NULL && other != meta);
    got = GetEnhMetaFileBits(other, sizeof copy, copy);
    result(" bits", got);
    DeleteEnhMetaFile(other);
    other = CopyEnhMetaFileW(meta, NULL);
    result("copy.w", other != NULL && other != meta);
    DeleteEnhMetaFile(other);
    DeleteEnhMetaFile(meta);
    SetLastError(MARK);
    result("deleted.description", GetEnhMetaFileDescriptionW(meta, 0, NULL));
    result("deleted.palette", GetEnhMetaFilePaletteEntries(meta, 0, NULL));
    result("deleted.copy", CopyEnhMetaFileA(meta, NULL) != NULL);
    result("null.description", GetEnhMetaFileDescriptionA(NULL, 0, NULL));
    result("null.copy", CopyEnhMetaFileW(NULL, NULL) != NULL);

    build(NULL, 0, NULL, 0);
    meta = SetEnhMetaFileBits(used, file);
    SetLastError(MARK);
    described(meta);
    painted(meta);
    DeleteEnhMetaFile(meta);

    SetLastError(MARK);
    meta = SetMetaFileBitsEx(sizeof windows, windows);
    other = CopyMetaFileW(meta, NULL);
    result("copy.wmf", other != NULL && other != meta);
    got = GetMetaFileBitsEx(other, sizeof back, back);
    result(" bits", got);
    result("wmf.as.emf", GetEnhMetaFileDescriptionW(meta, 0, NULL));
    result("wmf.emfcopy", CopyEnhMetaFileA(meta, NULL) != NULL);
    DeleteMetaFile(other);
    DeleteMetaFile(meta);
    result("deleted.copy.wmf", CopyMetaFileW(meta, NULL) != NULL);
    ExitProcess(42);
}
