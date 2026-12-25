/*
 * DrawTextA が VCL のパネルの見出しの旗 (DT_EXPANDTABS | DT_VCENTER と左・中央・右) でどう描くかの縦断シナリオ。体験版 c02c の Inno Setup の
 * ウィザードのパネルは、空の見出しを 0x45 (中央) で描く。DT_SINGLELINE は無い。
 *
 * 32 ビットの DIB に、背景を透かして黒で描き、答え・長方形・最後のエラーと、描いた画素のある行を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "paint.h"
#include "out.h"

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI DrawTextA(HDC dc, LPCSTR text, int count, RECT *rect, UINT flags);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

#define MARK 1234u
#define CX 96
#define CY 48

static DWORD *bits;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void rows(void) {
    char line[CX + 1];
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < CY; y++) {
        int drawn = 0;
        for (x = 0; x < CX; x++) {
            DWORD color = bits[y * CX + x] & 0xFFFFFFu;
            line[x] = color == 0xFFFFFFu ? '.' : color == 0 ? '#' : '?';
            drawn |= color != 0xFFFFFFu;
            bits[y * CX + x] = 0xFFFFFFu;
        }
        line[CX] = 0;
        if (drawn) {
            put_value("", (DWORD)y);
            put(" ");
            put(line);
            put("\r\n");
        }
    }
}

static void draw(HDC dc, const char *name, const char *text, int count, const RECT *from, UINT flags) {
    RECT rect = *from;
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = (DWORD)DrawTextA(dc, text, count, &rect, flags);
    error = GetLastError();
    put_value(name, got);
    put_value(" flags", flags);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_value(" error", error);
    put("\r\n");
    rows();
}

static void captions(HDC dc) {
    static const RECT WIDE = {3, 5, 90, 44};
    static const RECT NARROW = {30, 5, 51, 15};
    static const RECT TURNED = {60, 40, 20, 10};
    static const char JAPANESE[] = "\x8c\xa9\x96{ ab";
    UINT flags;
    for (flags = 0x44u; flags <= 0x46u; flags++) {
        draw(dc, "empty", "", -1, &WIDE, flags);
        draw(dc, "empty.turned", "", -1, &TURNED, flags);
        draw(dc, "none", "ab", 0, &WIDE, flags);
        draw(dc, "word", "word", -1, &WIDE, flags);
        draw(dc, "counted", "word", 3, &WIDE, flags);
        draw(dc, "japanese", JAPANESE, -1, &WIDE, flags);
        draw(dc, "narrow", JAPANESE, -1, &NARROW, flags);
        draw(dc, "lines", "a\r\nbcd", -1, &WIDE, flags);
        draw(dc, "blank", "a\r\n\r\nb", -1, &WIDE, flags);
        draw(dc, "tab", "a\tb", -1, &WIDE, flags);
        draw(dc, "mark", "a&bc", -1, &WIDE, flags);
        draw(dc, "marks", "a&&b", -1, &WIDE, flags);
    }
}

void entry(void) {
    static const char GOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";
    static DWORD info[10] = {40, CX, (DWORD)-CY, 0x00200001u, 0, 0, 0, 0, 0, 0};
    unsigned char logfont[60];
    HDC screen;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawpanel: start\r\n");
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    *(LONG *)&logfont[0] = -12;
    logfont[23] = 128;
    for (i = 0; GOTHIC[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)GOTHIC[i];
    }
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateDIBSection(screen, (const void *)info, 0, (void **)&bits, NULL, 0));
    for (i = 0; i < CX * CY; i++) {
        bits[i] = 0xFFFFFFu;
    }
    SelectObject(dc, CreateFontIndirectA(logfont));
    SetBkMode(dc, 1);
    captions(dc);
    put("drawpanel: end\r\n");
    ExitProcess(42);
}
