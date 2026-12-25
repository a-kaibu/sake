/*
 * 機械のフォントの、CP932 の文字ごとの送り幅 (gdi32 の GetTextExtentPoint32A)。em が 256 の面なので、高さ -256 の幅が hmtx の値になる。
 * 大きさごとに、hmtx を大きさに比べて丸めた値と違う文字の範囲 (CP932 の番号の順で続くもの) と差を書く。太字は 1 を引いて比べる。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, LPCSTR text, int length, SIZE *size);
IMPORT HANDLE WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, LPCSTR face);

static HDC dc;
static unsigned short units[0x8900];

/* 測る文字の範囲 (CP932 の番号の順): 一バイトの文字、長音、ひらがな、カタカナ、漢字の初めの 94 字。 */
static const unsigned short codes[][2] = {{0x20, 0x7E}, {0xA1, 0xDF}, {0x815B, 0x815B}, {0x829F, 0x82F1}, {0x8340, 0x837E}, {0x8380, 0x8396}, {0x889F, 0x88FC}};

/* 測る文字 code の次の測る文字 (最後の次は 0)。 */
static int following(int code) {
    unsigned i;
    for (i = 0; i < sizeof codes / sizeof *codes; i++) {
        if (code < codes[i][0]) {
            return codes[i][0];
        }
        if (code < codes[i][1]) {
            return code + 1;
        }
    }
    return 0;
}

static int width(int code) {
    char text[2];
    SIZE size = {0, 0};
    text[0] = (char)(code < 0x100 ? code : code >> 8);
    text[1] = (char)code;
    GetTextExtentPoint32A(dc, text, code < 0x100 ? 1 : 2, &size);
    return size.cx;
}

static void run(int first, int last, int delta) {
    if (delta != 0) {
        put(" ");
        put_hex((DWORD)first);
        put("-");
        put_hex((DWORD)last);
        put(":");
        put_hex((DWORD)delta);
    }
}

static void face(LPCSTR name, int height, int weight) {
    HANDLE font = CreateFontA(-height, 0, 0, 0, weight, 0, 0, 0, 128, 0, 0, 0, 0, name);
    HANDLE old = SelectObject(dc, font);
    int code;
    int first = 0;
    int last = 0;
    int delta = 0;
    if (height != 256) {
        put(name);
        put(" size=");
        put_hex((DWORD)height);
        put(" weight=");
        put_hex((DWORD)weight);
    }
    for (code = following(0); code != 0; code = following(code)) {
        int now;
        if (height == 256) {
            units[code] = (unsigned short)width(code);
            continue;
        }
        now = width(code) - (units[code] * height + 128) / 256 - (weight >= 600);
        if (now != delta) {
            run(first, last, delta);
            first = code;
            delta = now;
        }
        last = code;
    }
    run(first, last, delta);
    if (height != 256) {
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    static const char *const names[] = {"MS Gothic", "MS PGothic", "MS UI Gothic"};
    static const unsigned char sizes[] = {7, 9, 11, 13, 14, 22, 26, 31, 33, 47};
    unsigned i;
    unsigned at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("widedbcs: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < 3; i++) {
        face(names[i], 256, 400);
        for (at = 0; at < sizeof sizes; at++) {
            face(names[i], sizes[at], 400);
        }
        face(names[i], 13, 700);
        face(names[i], 24, 700);
    }
    put("widedbcs: exit\r\n");
    ExitProcess(42);
}
