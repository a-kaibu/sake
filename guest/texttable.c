/*
 * フォントのファイルの表・字の範囲・グリフの番号・文字集合・名前を、メモリのフォントと MS ゴシックの三つの面から読むゲスト。
 */
#include "answer.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *data, DWORD size, void *reserved, DWORD *count);
IMPORT DWORD WINAPI GetGlyphIndicesW(HDC dc, const WCHAR *text, int len, WORD *out, DWORD flags);
IMPORT DWORD WINAPI GetKerningPairsA(HDC dc, DWORD count, void *out);
IMPORT DWORD WINAPI GetKerningPairsW(HDC dc, DWORD count, void *out);
IMPORT int WINAPI GetTextCharset(HDC dc);
IMPORT int WINAPI GetTextCharsetInfo(HDC dc, void *signature, DWORD flags);
IMPORT int WINAPI GetTextFaceW(HDC dc, int size, WCHAR *face);
IMPORT DWORD WINAPI GetFontData(HDC dc, DWORD table, DWORD offset, void *out, DWORD size);
IMPORT DWORD WINAPI GetFontUnicodeRanges(HDC dc, void *out);

#define ROOM 0x2000

static DWORD room[ROOM];

static void out_words(const char *name, DWORD count) {
    DWORD used = count;
    while (used > 0 && room[used - 1] == 0xEEEEEEEEu) {
        used--;
    }
    words(name, room, used);
}

/* 答えと最後のエラーと、書かれた語。 */
#define WRITTEN(name, count, call) do { untouched(room, (count) + 2); ANSWER(name, call); out_words(" out", (count) + 2); } while (0)

/* 長い答えは、書かれたバイトの数と混ぜた値だけにする。 */
static void digest(const char *name, DWORD bytes) {
    const BYTE *at = (const BYTE *)room;
    DWORD hash = 0x811C9DC5u;
    DWORD i;
    for (i = 0; i < bytes; i++) {
        hash = (hash ^ at[i]) * 0x01000193u;
    }
    put(name);
    put(" ");
    put_hex(bytes);
    put(" ");
    put_hex(hash);
    put("\r\n");
}

static const WCHAR LETTERS[] = {'A', 'b', '0', ' ', '-', 0x3042, 0x4E9C, 0xFF71, 0x30FB, 0x00E9, 0x2010, 0xFFFF, 0x0E01, 0};

static void glyphs(HDC dc) {
    static WORD indices[32];
    DWORD i;
    for (i = 0; i < 3; i++) {
        const DWORD flags = i == 2 ? 2 : i;
        int k;
        for (k = 0; k < 32; k++) {
            indices[k] = 0xEEEE;
        }
        put_hex(flags);
        put(" ");
        ANSWER("indices", GetGlyphIndicesW(dc, LETTERS, 13, indices, flags));
        words(" out", indices, 8);
    }
    ANSWER("indices.count", GetGlyphIndicesW(dc, LETTERS, 13, NULL, 0));
    ANSWER("indices.nothing", GetGlyphIndicesW(dc, LETTERS, 0, NULL, 0));
    ANSWER("indices.none", GetGlyphIndicesW(dc, LETTERS, 0, indices, 0));
    ANSWER("indices.null", GetGlyphIndicesW(dc, NULL, 3, indices, 0));
}

#define TAG(a, b, c, d) ((DWORD)(a) | (DWORD)(b) << 8 | (DWORD)(c) << 16 | (DWORD)(d) << 24)

static void tables(HDC dc) {
    static const DWORD tags[] = {TAG('h', 'e', 'a', 'd'), TAG('c', 'm', 'a', 'p'), TAG('O', 'S', '/', '2'), TAG('k', 'e', 'r', 'n'), TAG('d', 'a', 'e', 'h'), 0, TAG('t', 't', 'c', 'f')};
    DWORD i, got;
    for (i = 0; i < 7; i++) {
        put_hex(tags[i]);
        put(" ");
        ANSWER("table.size", GetFontData(dc, tags[i], 0, NULL, 0));
        untouched(room, 0x100);
        ANSWER(" read", got = GetFontData(dc, tags[i], 0, room, 0x36));
        digest(" bytes", 0x40);
        untouched(room, 0x100);
        ANSWER(" offset", got = GetFontData(dc, tags[i], 0x30, room, 0x20));
        digest(" bytes", 0x40);
        ANSWER(" null.sized", GetFontData(dc, tags[i], 0, NULL, 4));
        ANSWER(" zero.sized", GetFontData(dc, tags[i], 0, room, 0));
        ANSWER(" size.at", GetFontData(dc, tags[i], 0x10, NULL, 0));
        ANSWER(" beyond", GetFontData(dc, tags[i], 0x7FFFFFF0u, room, 4));
    }
    ANSWER("ranges.size", got = GetFontUnicodeRanges(dc, NULL));
    if (got <= sizeof room) {
        room[0] = 0;
        ANSWER("ranges", got = GetFontUnicodeRanges(dc, room));
        words(" head", room, 10);
        digest(" bytes", got);
    }
    ANSWER("kerning.a", GetKerningPairsA(dc, 0, NULL));
    ANSWER("kerning.w", GetKerningPairsW(dc, 0, NULL));
    WRITTEN("kerning.w.some", 8, GetKerningPairsW(dc, 4, room));
    WRITTEN("kerning.w.none", 8, GetKerningPairsW(dc, 0, room));
    ANSWER("charset", GetTextCharset(dc));
    WRITTEN("charset.info", 6, GetTextCharsetInfo(dc, room, 0));
    ANSWER("charset.info.null", GetTextCharsetInfo(dc, NULL, 0));
    WRITTEN("charset.info.flags", 6, GetTextCharsetInfo(dc, room, 1));
    ANSWER("face.size", GetTextFaceW(dc, 0, NULL));
    ANSWER("face.null", GetTextFaceW(dc, 5, NULL));
    WRITTEN("face", 16, GetTextFaceW(dc, 32, (WCHAR *)room));
    WRITTEN("face.short", 16, GetTextFaceW(dc, 4, (WCHAR *)room));
    WRITTEN("face.one", 16, GetTextFaceW(dc, 1, (WCHAR *)room));
    WRITTEN("face.zero", 16, GetTextFaceW(dc, 0, (WCHAR *)room));
    WRITTEN("face.negative", 16, GetTextFaceW(dc, -1, (WCHAR *)room));
}

static void all(HDC dc) {
    glyphs(dc);
    tables(dc);
}

void entry(void) {
    static const struct { const char *title; const char *face; int height; int weight; DWORD charset; } fonts[] = {
        {"memory", "Kikizake 7e471000", -32, 400, 0}, {"memory.sjis", "Kikizake 7e471000", 40, 400, 128}, {"memory.bold", "Kikizake 7e471000", -32, 700, 0},
        {"gothic", "MS Gothic", -16, 400, 128}, {"gothic.ansi", "MS Gothic", -32, 400, 0}, {"pgothic", "MS PGothic", -12, 400, 128}, {"pgothic.big", "MS PGothic", -33, 700, 128}, {"ui", "MS UI Gothic", 20, 400, 128},
    };
    HDC dc;
    DWORD count, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    AddFontMemResourceEx(FONT_OS2, (DWORD)sizeof(FONT_OS2), NULL, &count);
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < sizeof fonts / sizeof fonts[0]; i++) {
        HGDIOBJ font = CreateFontA(fonts[i].height, 0, 0, 0, fonts[i].weight, 0, 0, 0, fonts[i].charset, 0, 0, 0, 0, fonts[i].face);
        HGDIOBJ old = SelectObject(dc, font);
        put("# ");
        put(fonts[i].title);
        put("\r\n");
        all(dc);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    put("# null\r\n");
    all(NULL);
    put("# other\r\n");
    all((HDC)GetStockObject(WHITE_BRUSH));
    ExitProcess(42);
}
