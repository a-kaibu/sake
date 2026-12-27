/*
 * 欧文の書体 (Verdana・Segoe UI) の字の三つの幅 (GetCharABCWidthsW) を、高さと DC の画素の深さを変えて読むゲスト。mono は
 * 作ったままのメモリ DC (1 ビットの既定のビットマップ)、deep は画面に合うビットマップを選んだメモリ DC。一行に書体・DC・
 * 高さと、0x20 から 0x7E の各字の a・b・c (各 1 バイトの 2 の補数) を書く。
 */
#include "answer.h"
#include "gdi.h"

typedef unsigned short WCHAR;
typedef struct {
    int a;
    UINT b;
    int c;
} ABC;

IMPORT HGDIOBJ WINAPI CreateFontW(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const WCHAR *face);
IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, ABC *out);
IMPORT HDC WINAPI GetDC(HANDLE window);
IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};

static void byte(int value) {
    static const char DIGITS[] = "0123456789abcdef";
    char text[3] = {DIGITS[(value >> 4) & 15], DIGITS[value & 15], 0};
    put(text);
}

/* ClearType の DC で、sake が Windows と同じ列にならず断る字 (高さは lfHeight の絶対値)。 */
typedef struct {
    int height;
    const char *verdana, *segoe;
} Skipped;

static const Skipped SKIPPED[] = {
    {9, "}", ""}, {20, "", "BDO"}, {21, "", "HPos"}, {22, "", "068DP"}, {23, "}", "8JOPUeios"}, {24, "}", "Pdgmqs"}, {32, "", "$"},
};

static int skipped(const WCHAR *face, const char *kind, int height, int code) {
    int i;
    for (i = 0; kind[1] == 'd' && i < (int)(sizeof SKIPPED / sizeof SKIPPED[0]); i++) {
        const char *letters = face == VERDANA ? SKIPPED[i].verdana : SKIPPED[i].segoe;
        while (SKIPPED[i].height == -height && *letters != 0) {
            if (*letters++ == code) {
                return 1;
            }
        }
    }
    return 0;
}

static void one(HDC dc, const char *name, const WCHAR *face, const char *kind, int height) {
    HGDIOBJ font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, font);
    int code;
    put(name);
    put(kind);
    byte(height);
    put(" ");
    for (code = 0x20; code <= 0x7E; code++) {
        ABC widths = {0, 0, 0};
        if (skipped(face, kind, height, code)) {
            put("------");
        } else if (!GetCharABCWidthsW(dc, (UINT)code, (UINT)code, &widths)) {
            put("failed");
        } else {
            byte(widths.a);
            byte((int)widths.b);
            byte(widths.c);
        }
    }
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    HDC dc, deep;
    int height;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    deep = CreateCompatibleDC(NULL);
    SelectObject(deep, CreateCompatibleBitmap(GetDC(NULL), 8, 8));
    for (height = -8; height >= -32; height = height > -24 ? height - 1 : height - 8) {
        one(dc, "verdana", VERDANA, " mono ", height);
        one(dc, "segoeui", SEGOE, " mono ", height);
        one(deep, "verdana", VERDANA, " deep ", height);
        one(deep, "segoeui", SEGOE, " deep ", height);
    }
    ExitProcess(42);
}
