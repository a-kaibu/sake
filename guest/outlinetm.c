/*
 * GetOutlineTextMetricsA (日本語版 Windows の 932 で測る)。吉里吉里 (体験版 9ecf) は ＭＳ Ｐゴシック (高さ -24、
 * SHIFTJIS_CHARSET、太さ 400 と 700) を選び、バッファ NULL で大きさを尋ねてから同じ大きさで受け取る。
 *
 * バッファは 0xEE で埋める。OUTLINETEXTMETRICA の 212 バイトを 4 バイトずつ、続きの文字列をバイトで書き、
 * (詰め物の 4 バイトは「..」)、大きさの足りない・多い・NULL のバッファの答えと最後のエラー (先に 1234)、書かれた終わりも書く。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline,
                                  DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality,
                                  DWORD pitch, const char *face);
IMPORT UINT WINAPI GetOutlineTextMetricsA(HDC dc, UINT size, void *metrics);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);

#define MARK 1234u
#define ROOM 1024
#define FIXED_BYTES 212

static BYTE buffer[ROOM];

static void put_byte(unsigned value) {
    static const char HEX[] = "0123456789abcdef";
    char digits[3];
    digits[0] = HEX[(value >> 4) & 0xFu];
    digits[1] = HEX[value & 0xFu];
    digits[2] = 0;
    put(digits);
}

static UINT ask(HDC dc, const char *name, UINT size, int null) {
    UINT got;
    DWORD error;
    DWORD touched = 0;
    int i;
    for (i = 0; i < ROOM; i++) {
        buffer[i] = 0xEE;
    }
    SetLastError(MARK);
    got = GetOutlineTextMetricsA(dc, size, null ? NULL : buffer);
    error = GetLastError();
    for (i = 0; i < ROOM; i++) {
        if (buffer[i] != 0xEE) {
            touched = (DWORD)i + 1;
        }
    }
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" touched=");
    put_hex(touched);
    put("\r\n");
    return got;
}

static void dump(UINT bytes) {
    UINT i;
    for (i = 0; i < bytes && i < ROOM; i++) {
        if (i % 32 == 0) {
            put(i == 0 ? "  " : "\r\n  ");
        } else if (i % 4 == 0) {
            put(" ");
        }
        /* 詰め物の 57 から 59 と 71 には、Windows が決まった値を書かない。 */
        if ((i >= 57 && i <= 59) || i == 71) {
            put("..");
        } else {
            put_byte(buffer[i]);
        }
    }
    put("\r\n");
}

/* GetTextMetricsA の 53 バイト (otmTextMetrics と同じか) と GetTextMetricsW の文字と形の欄。 */
static void plain(HDC dc) {
    static BYTE wide[64];
    BYTE metrics[60];
    DWORD differ = 0;
    int i;
    GetTextMetricsA(dc, metrics);
    for (i = 0; i < 53; i++) {
        differ += metrics[i] != buffer[4 + i];
    }
    line(" plain.differ", differ);
    if (GetTextMetricsW(dc, wide)) {
        put(" wide=");
        for (i = 44; i < 57; i++) {
            put_byte(wide[i]);
        }
        put("\r\n");
    }
}

static void font(HDC dc, const char *name, int height, int weight, DWORD italic, DWORD charset, const char *face) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, weight, italic, 0, 0, charset, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, font);
    UINT need;
    put(name);
    put("\r\n");
    need = ask(dc, " size", 0, 1);
    ask(dc, " exact", need, 0);
    dump(need);
    plain(dc);
    ask(dc, " short", need - 1, 0);
    dump(FIXED_BYTES);
    ask(dc, " fixed", FIXED_BYTES, 0);
    dump(FIXED_BYTES);
    ask(dc, " small", 60, 0);
    dump(60);
    ask(dc, " most", FIXED_BYTES - 1, 0);
    dump(FIXED_BYTES - 1);
    ask(dc, " three", 3, 0);
    dump(3);
    ask(dc, " large", ROOM, 0);
    ask(dc, " null.sized", need, 1);
    ask(dc, " zero.buffer", 0, 0);
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    static const char pgothic[] = "\x82\x6c\x82\x72 \x82\x6f\x83\x53\x83\x56\x83\x62\x83\x4e";
    static const char gothic[] = "\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e";
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("outlinetm: start\r\n");
    dc = CreateCompatibleDC(NULL);
    ask(NULL, "null.dc", 0, 1);
    ask(NULL, "null.dc.buffer", ROOM, 0);
    font(dc, "p24", -24, 400, 0, 0x80, pgothic);
    font(dc, "p24b", -24, 700, 0, 0x80, pgothic);
    font(dc, "p24.english", -24, 400, 0, 0x80, "MS PGothic");
    font(dc, "p12", -12, 400, 0, 0x80, pgothic);
    font(dc, "p17", -17, 0, 0, 0x80, pgothic);
    font(dc, "g24", -24, 400, 0, 0x80, gothic);
    font(dc, "u24", -24, 400, 0, 0x80, "MS UI Gothic");
    font(dc, "p24.ansi", -24, 400, 0, 0, pgothic);
    font(dc, "g24.ansi", -24, 400, 0, 0, gothic);
    font(dc, "u12.ansi", -12, 400, 0, 0, "MS UI Gothic");
    DeleteDC(dc);
    put("outlinetm: end\r\n");
    ExitProcess(42);
}
