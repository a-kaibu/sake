/*
 * システムのフォント (msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) の計測: CreateFontA で名前を
 * 選び、メモリの DC で GetTextFaceA・GetTextMetricsA・GetTextExtentPoint32A (ダイアログの基準の単位に使う
 * 52 の英字)・GetCharWidth32A (0x20 から 0x7E)・GetCharABCWidthsA を測る。ダイアログのテンプレートの書体
 * (ＭＳ Ｐゴシック 9 ポイント = 高さ -12) を sake が同じに測れることを確かめる。CI の Windows には
 * scripts/ci/system-fonts.ps1 が Windows 実機 (808) と同じ msgothic.ttc を入れる。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, unsigned first, unsigned last, void *widths);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, unsigned first, unsigned last, void *abc);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT HGDIOBJ WINAPI GetStockObject(int what);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ obj);
IMPORT BOOL WINAPI DeleteDC(HDC dc);

static const char LETTERS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

static void metrics(HDC dc, const char *tag) {
    static unsigned char tm[56];
    LONG *v = (LONG *)tm;
    int i;
    if (!GetTextMetricsA(dc, tm)) {
        put(tag); put(".tm.fail=1\r\n");
        return;
    }
    /* tmHeight から tmDigitizedAspectY までの 11 の LONG、続く 4 文字 (First・Last・Default・Break) と 5 バイト。 */
    put(tag); put(".tm=");
    for (i = 0; i < 11; i++) {
        put_hex((DWORD)v[i]);
        put(" ");
    }
    for (i = 44; i < 53; i++) {
        put_hex(tm[i]);
        put(" ");
    }
    put("\r\n");
}

static void measure(HDC dc, const char *face, int height, int weight, DWORD charset, const char *tag) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, charset, 0, 0, 0, 0, face);
    HGDIOBJ old;
    char got[64];
    DWORD size[2];
    static DWORD w[96];
    static DWORD abc[3 * 4];
    int i;
    int n;
    if (font == NULL) {
        put(tag); put(".create.fail=1\r\n");
        return;
    }
    old = SelectObject(dc, font);
    for (i = 0; i < 64; i++) {
        got[i] = 0;
    }
    n = GetTextFaceA(dc, 64, got);
    put(tag); put(".face="); put(got); put(" "); put_hex((DWORD)n); put("\r\n");
    metrics(dc, tag);
    if (GetTextExtentPoint32A(dc, LETTERS, 52, size)) {
        put(tag); put(".letters="); put_hex(size[0]); put(" "); put_hex(size[1]); put("\r\n");
    } else {
        put(tag); put(".letters.fail=1\r\n");
    }
    if (GetCharWidth32A(dc, 0x20, 0x7E, w)) {
        put(tag); put(".widths=");
        for (i = 0; i < 0x5F; i++) {
            put_hex(w[i]);
            put(" ");
        }
        put("\r\n");
    } else {
        put(tag); put(".widths.fail=1\r\n");
    }
    if (GetCharABCWidthsA(dc, 'f', 'i', abc)) {
        put(tag); put(".abc=");
        for (i = 0; i < 12; i++) {
            put_hex(abc[i]);
            put(" ");
        }
        put("\r\n");
    } else {
        put(tag); put(".abc.fail=1\r\n");
    }
    SelectObject(dc, old);
    line("deleted", (DWORD)(DeleteObject(font) != 0));
}

void entry(void) {
    static const int heights[] = {-10, -11, -12, -13, -14, -16, -20, -24, 12, 16};
    static const char *const names[] = {"MS PGothic", "MS Gothic", "MS UI Gothic"};
    static const char *const tags[] = {"p", "g", "ui"};
    char tag[16];
    HDC dc;
    int f;
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysfont: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (f = 0; f < 3; f++) {
        for (k = 0; k < 10; k++) {
            int h = heights[k];
            int a = h < 0 ? -h : h;
            int t = 0;
            const char *s = tags[f];
            while (*s != 0) {
                tag[t++] = *s++;
            }
            tag[t++] = h < 0 ? 'n' : 'h';
            tag[t++] = (char)('0' + a / 10);
            tag[t++] = (char)('0' + a % 10);
            tag[t] = 0;
            measure(dc, names[f], h, 400, 0, tag);
        }
    }
    /* 太字 (合成の太字か) と SHIFTJIS_CHARSET の同じ名前 */
    measure(dc, "MS PGothic", -12, 700, 0, "pn12b");
    measure(dc, "MS PGothic", -12, 400, 128, "pn12sj");
    line("dc", (DWORD)(DeleteDC(dc) != 0));
    put("sysfont: end\r\n");
    ExitProcess(42);
}
