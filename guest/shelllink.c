/*
 * 日本語版 Windows の MS Shell Dlg 2 (寸法は Tahoma) が日本語の字を引く MS UI Gothic の大きさ。頼んだ高さ (asked、lfHeight) ごとに、
 * どの em の画素の数 (size) の MS UI Gothic を何画素 (shift) 下へずらして描いたものと同じ画素になるかを調べる。同じものが無ければ
 * size と shift を書かない。
 */
#include "out.h"
#include "gdi.h"
#include "user.h"
#include "canvas.h"

typedef struct {
    LONG height, ascent, descent, internal, external, ave, max, weight, overhang, aspect_x, aspect_y;
    unsigned char first, last, def, brk, italic, underlined, struck, pitch, charset;
} TEXTMETRICA;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

#define TRANSPARENT 1

/* 起動メニュー */
static const char MENU[] = "\x8b\x4e\x93\xae\x83\x81\x83\x6a\x83\x85\x81\x5b";

static CANVAS paper;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 選んだフォントで MENU を高さ y に描いた画素の要約。 */
static DWORD drawn(int y) {
    wash(&paper, 0);
    TextOutA(paper.dc, 5, y, MENU, sizeof MENU - 1);
    return digest(&paper);
}

/* 高さ -size の MS UI Gothic で、picture と同じ画素になるずれを書く。無ければ偽。 */
static BOOL matched(int size, DWORD picture) {
    HGDIOBJ gothic = CreateFontA(-size, 0, 0, 0, 400, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS UI Gothic");
    HGDIOBJ old = SelectObject(paper.dc, gothic);
    BOOL found = FALSE;
    int shift;
    for (shift = 0; shift <= 8 && !found; shift++) {
        if (drawn(10 + shift) == picture) {
            field("size", (DWORD)size);
            field("shift", (DWORD)shift);
            found = TRUE;
        }
    }
    SelectObject(paper.dc, old);
    DeleteObject(gothic);
    return found;
}

/* lfHeight が height の MS Shell Dlg 2 と同じ画素の MS UI Gothic。 */
static void row(int height) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, 400, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS Shell Dlg 2");
    HGDIOBJ old = SelectObject(paper.dc, font);
    TEXTMETRICA metrics;
    DWORD picture;
    int size;
    int other;
    GetTextMetricsA(paper.dc, &metrics);
    picture = drawn(10);
    SelectObject(paper.dc, old);
    DeleteObject(font);
    put("row");
    field("asked", (DWORD)height);
    size = metrics.height - metrics.internal;
    for (other = size; other <= size + 4 && !matched(other, picture); other++) {
    }
    put("\r\n");
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shelllink: start\r\n");
    paper = canvas(170, 60, 32);
    if (paper.bits == NULL) {
        ExitProcess(1);
    }
    SetTextColor(paper.dc, RGB(255, 255, 255));
    SetBkMode(paper.dc, TRANSPARENT);
    for (i = -32; i <= 39; i++) {
        if (i <= -8 || i >= 10) {
            row(i);
        }
    }
    put("shelllink: end\r\n");
    ExitProcess(42);
}
