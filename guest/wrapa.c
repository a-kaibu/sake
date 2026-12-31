/*
 * 幅で折り返す字の並びの大きさを DrawTextA で測る縦断シナリオ。Win16 の Castle of the Winds は、呪文を覚えた知らせの大きさを
 * DrawTextA の旗 0x450 (DT_CALCRECT | DT_EXPANDTABS | DT_WORDBREAK) で測る。
 *
 * 書体・文・旗ごとに、長方形の幅を 0 から 320 まで 1 ずつ変え、答えと右下の同じ幅の続きを一行にまとめる (最後のエラーが変わらなければ
 * 書かない)。長さは文字の数と -1 の両方を呼ぶ。
 */
#include "paint.h"
#include "out.h"

IMPORT int WINAPI DrawTextA(HDC dc, const char *text, int count, RECT *rect, UINT flags);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);

#define MARK 1234u
#define WIDEST 320

static const char *const TEXTS[] = {
    "You learn the spell of Heal Minor Wounds",
    "The quick  brown fox-jumps, over (the) lazy dog.",
    "ab   cd   ",
    "   ab cd",
    "abcdefghijklmnopqrstuvwxyz",
    "ab cd\r\nef gh\nij\r\rkl",
    "ab\tcd\tef gh",
    "ab &cd e&&f pass(&P):",
    "caf\xe9 \xfc" "ber \xa9 2026",
    "x",
    "",
};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void run(HDC dc, int text, UINT flags, int count) {
    int from = 0;
    int width;
    DWORD last[4] = {0, 0, 0, 0};
    put_value("text", (DWORD)text);
    put_value(" flags", flags);
    put_value(" count", (DWORD)count);
    put("\r\n");
    for (width = 0; width <= WIDEST + 1; width++) {
        RECT rect;
        DWORD now[4];
        rect.left = 3;
        rect.top = 5;
        rect.right = 3 + width;
        rect.bottom = 7;
        SetLastError(MARK);
        now[0] = (DWORD)DrawTextA(dc, TEXTS[text], count, &rect, flags);
        now[3] = GetLastError();
        now[1] = (DWORD)(rect.right - rect.left);
        now[2] = (DWORD)(rect.bottom - rect.top);
        if (width == WIDEST + 1 || (width != 0 && (now[0] != last[0] || now[1] != last[1] || now[2] != last[2] || now[3] != last[3]))) {
            put_value(" from", (DWORD)from);
            put_value(" got", last[0]);
            put_value(" cx", last[1]);
            put_value(" cy", last[2]);
            if (last[3] != MARK) {
                put_value(" error", last[3]);
            }
            put("\r\n");
            from = width;
        }
        last[0] = now[0];
        last[1] = now[1];
        last[2] = now[2];
        last[3] = now[3];
    }
}

static void font(HDC dc, const char *face, int height, int weight) {
    HGDIOBJ made = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, 0, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, made);
    int text;
    put(face);
    put_value(" height", (DWORD)height);
    put("\r\n");
    for (text = 0; text < (int)(sizeof(TEXTS) / sizeof(TEXTS[0])); text++) {
        int count = (int)length(TEXTS[text]);
        run(dc, text, 0x450u, count);
        if (text < 2 || text > 4) {
            run(dc, text, 0x440u, -1);
            run(dc, text, 0xC50u, count);
            if (count != 0) {
                run(dc, text, 0x550u, -1);
            }
        }
    }
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wrapa: start\r\n");
    screen = GetDC(NULL);
    font(screen, "Arial", -16, 400);
    font(screen, "MS Sans Serif", -11, 700);
    ReleaseDC(NULL, screen);
    put("wrapa: end\r\n");
    ExitProcess(42);
}
