/*
 * GetGlyphOutlineA の文字の引数の読み方 (体験版 7766)。char を符号付きのまま広げた 0xFFBA のように、先のバイトが
 * 2 バイトの字の先のバイトでない値、上の 16 ビットに値のある値、2 バイトの字の後のバイトにならない値、CP932 に無い並びを尋ねる。
 *
 * 高さ 18 の MS Gothic・MS PGothic・MS UI Gothic を、文字集合 SHIFTJIS_CHARSET・ANSI_CHARSET・DEFAULT_CHARSET で選ぶ。値ごとに、
 * 必要な大きさ・GLYPHMETRICS・書かれた全てのバイトの FNV-1a を 1 行で書く (同じ字なら同じ行になる)。最後のエラーは変わったときだけ書く。
 * 0 から 0xFF の 1 バイトの字は全て (つないだ別のフォントから描く 0x02・0x0C・0x7F と、932 の 0xA5 は 0 とだけ書いて除く) 尋ね、同じものを一つにまとめたハッシュを 8 個ずつ 1 行に書く。
 * MS Gothic の SHIFTJIS_CHARSET と ANSI_CHARSET の他は、値ごとの答えも同じハッシュで書く。
 * 外字 (0xF040 から 0xF9FC) は、機械に登録した外字のフォントから描かれるので尋ねない。
 */
#include "out.h"
#include "glyphfold.h"

IMPORT DWORD WINAPI GetGlyphOutlineA(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *room,
                                     const DWORD *matrix);

#define MARK 1234u
#define ANSI_CHARSET 0u

static const DWORD CHARS[] = {
    /* 先のバイトでない上のバイト */
    0x0141, 0x4142, 0x7FBA, 0x80BA, 0xA0BA, 0xA141, 0xBA41, 0xDFBA, 0xFD41, 0xFDBA, 0xFEBA, 0xFF00, 0xFF41, 0xFF81, 0xFFA1, 0xFFBA,
    0xFFDF, 0xFFE0, 0xFFFF,
    /* 上の 16 ビット */
    0x00010041, 0x000182A0, 0x12348140, 0xFFFF82A0, 0xFFFFFF41, 0xFFFFFFBA, 0xFFFFFFFF,
    /* 正しい対 */
    0x8140, 0x8145, 0x82A0, 0x88A4, 0xED40, 0xFA40, 0xFC4B,
    /* 後のバイトにならない値と、CP932 に無い並び */
    0x8100, 0x8120, 0x8130, 0x813F, 0x81FD, 0x81FF, 0x8240, 0x8540, 0x9FFF, 0xEAA5, 0xFC4C, 0xFCFC,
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

/* 1 バイトの字 ch の答えの全て (最後のエラーも) を一つにまとめたハッシュ。 */
static DWORD single(HDC dc, DWORD ch) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
    DWORD hash;
    DWORD need;
    DWORD error;
    SetLastError(MARK);
    need = GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    error = GetLastError();
    hash = fold(fold(fold(NOTHING, &need, sizeof(need)), &metrics, sizeof(metrics)), &error, sizeof(error));
    if (need != 0 && need <= ROOM) {
        GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, need, buffer, IDENTITY);
        hash = fold(hash, buffer, need);
    }
    return hash;
}

/* ハッシュを 8 個ずつ 1 行に書く。 */
static void entry_of(DWORD at, DWORD hash) {
    if (at % 8 == 0) {
        field("  ", at);
    }
    field(" ", hash);
    if (at % 8 == 7) {
        put("\r\n");
    }
}

static void singles(HDC dc, DWORD charset) {
    DWORD ch;
    for (ch = 0; ch <= 0xFF; ch++) {
        int linked = ch == 0x02 || ch == 0x0C || ch == 0x7F || (charset != ANSI_CHARSET && ch == 0xA5);
        entry_of(ch, linked ? 0 : single(dc, ch));
    }
}

static void font(HDC dc, const char *face, DWORD charset, int listed) {
    HGDIOBJ made = CreateFontA(18, 0, 0, 0, 0, 0, 0, 0, charset, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, made);
    UINT i;
    put(face);
    field(" charset=", charset);
    put("\r\n");
    singles(dc, charset);
    for (i = 0; i < sizeof(CHARS) / sizeof(CHARS[0]); i++) {
        if (listed) {
            one(dc, CHARS[i]);
        } else {
            entry_of(i, single(dc, CHARS[i]));
        }
    }
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphchar: start\r\n");
    dc = CreateCompatibleDC(NULL);
    font(dc, "MS Gothic", 0x80, 1);
    font(dc, "MS Gothic", 0, 1);
    font(dc, "MS Gothic", 1, 0);
    font(dc, "MS PGothic", 0x80, 0);
    font(dc, "MS PGothic", 0, 0);
    font(dc, "MS UI Gothic", 0x80, 0);
    font(dc, "MS UI Gothic", 0, 0);
    DeleteDC(dc);
    put("glyphchar: end\r\n");
    ExitProcess(42);
}
