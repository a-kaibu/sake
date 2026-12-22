/*
 * GetGlyphOutlineA の文字の引数の読み方 (体験版 7766)。char を符号付きのまま広げた 0xFFBA のように、先のバイトが
 * 2 バイトの字の先のバイトでない値、上の 16 ビットに値のある値、2 バイトの字の後のバイトにならない値、CP932 に無い並びを尋ねる。
 *
 * 高さ 18 の MS Gothic を、文字集合 SHIFTJIS_CHARSET・ANSI_CHARSET・DEFAULT_CHARSET で選ぶ。値ごとに、必要な大きさ・
 * GLYPHMETRICS・書かれた全てのバイトの FNV-1a を 1 行で書く (同じ字なら同じ行になる)。最後のエラーは変わったときだけ書く。
 */
#include "out.h"
#include "glyphs.h"

IMPORT DWORD WINAPI GetGlyphOutlineA(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *room,
                                     const DWORD *matrix);

#define MARK 1234u

static const DWORD CHARS[] = {
    /* 1 バイト */
    0x00, 0x01, 0x1F, 0x20, 0x30, 0x3F, 0x41, 0x7E, 0x7F, 0x80, 0x81, 0x9F, 0xA0, 0xA1, 0xA5, 0xBA, 0xDF, 0xE0, 0xFC, 0xFD, 0xFE, 0xFF,
    /* 先のバイトでない上のバイト */
    0x0141, 0x4142, 0x7FBA, 0x80BA, 0xA0BA, 0xA141, 0xBA41, 0xDFBA, 0xFD41, 0xFDBA, 0xFEBA, 0xFF00, 0xFF41, 0xFF81, 0xFFA1, 0xFFBA,
    0xFFDF, 0xFFE0, 0xFFFF,
    /* 上の 16 ビット */
    0x00010041, 0x000182A0, 0x12348140, 0xFFFF82A0, 0xFFFFFF41, 0xFFFFFFBA, 0xFFFFFFFF,
    /* 正しい対 */
    0x8140, 0x8145, 0x82A0, 0x88A4, 0xED40, 0xFA40, 0xFC4B,
    /* 後のバイトにならない値と、CP932 に無い並び */
    0x8100, 0x8120, 0x8130, 0x813F, 0x817F, 0x81FD, 0x81FF, 0x8240, 0x8540, 0x9FFF, 0xEAA5, 0xF040, 0xF9FC, 0xFC4C, 0xFCFC,
};

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void one(HDC dc, DWORD ch) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
    DWORD need;
    DWORD error;
    SetLastError(MARK);
    need = GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    error = GetLastError();
    field("char ", ch);
    field(" need=", need);
    field(" box=", metrics.box_x);
    field(",", metrics.box_y);
    field(" origin=", (DWORD)metrics.origin.x);
    field(",", (DWORD)metrics.origin.y);
    field(" inc=", (DWORD)(LONG)metrics.inc_x);
    field(",", (DWORD)(LONG)metrics.inc_y);
    if (error != MARK) {
        field(" error=", error);
    }
    if (need != 0 && need <= ROOM) {
        DWORD got = GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, need, buffer, IDENTITY);
        field(" got=", got);
        field(" hash=", fold(NOTHING, buffer, need));
    }
    put("\r\n");
}

static void font(HDC dc, DWORD charset) {
    HGDIOBJ made = CreateFontA(18, 0, 0, 0, 0, 0, 0, 0, charset, 0, 0, 0, 0, "MS Gothic");
    HGDIOBJ old = SelectObject(dc, made);
    UINT i;
    field("charset=", charset);
    put("\r\n");
    for (i = 0; i < sizeof(CHARS) / sizeof(CHARS[0]); i++) {
        one(dc, CHARS[i]);
    }
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphchar: start\r\n");
    dc = CreateCompatibleDC(NULL);
    font(dc, 0x80);
    font(dc, 0);
    font(dc, 1);
    DeleteDC(dc);
    put("glyphchar: end\r\n");
    ExitProcess(42);
}
