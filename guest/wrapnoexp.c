/*
 * DT_EXPANDTABS の無い DrawTextA で字の並びの大きさを測る縦断シナリオ。Win16 の Castle of the Winds は、町の話の大きさを
 * DrawTextA の旗 0xC10 (DT_CALCRECT | DT_NOPREFIX | DT_WORDBREAK) で測る。
 *
 * 画面の DC の既定の書体 (System) で、文・旗ごとに、長方形の幅を 0 から 320 まで 1 ずつ変え、答えと右下の同じ幅の続きを一行にまとめる (最後のエラーが変わらなければ
 * 書かない)。
 */
#include "paint.h"
#include "out.h"

IMPORT int WINAPI DrawTextA(HDC dc, const char *text, int count, RECT *rect, UINT flags);

#define MARK 1234u
#define WIDEST 320

static const char *const TEXTS[] = {
    "You gaze once more at the ruins.  Grimly, you vow.\r\n\r\nThe marauders pillaged the farm.\r\n",
    "ab\tcd\tef gh",
    "\tab cd",
    "ab cd\t",
    "ab\t\tcd\r\nef\tgh",
    "ab &cd e&&f",
    "ab cd\r\nef gh\nij\r\rkl",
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

static void all(HDC dc) {
    static const UINT FLAGS[] = {0x400u, 0x410u, 0xC00u, 0xC10u};
    int text;
    int flag;
    for (text = 0; text < (int)(sizeof(TEXTS) / sizeof(TEXTS[0])); text++) {
        int count = (int)length(TEXTS[text]);
        for (flag = 0; flag < 4; flag++) {
            run(dc, text, FLAGS[flag], count);
            if (count != 0 && (FLAGS[flag] & 0x800u) != 0) {
                run(dc, text, FLAGS[flag], -1);
            }
        }
    }
}

void entry(void) {
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wrapnoexp: start\r\n");
    screen = GetDC(NULL);
    all(screen);
    ReleaseDC(NULL, screen);
    put("wrapnoexp: end\r\n");
    ExitProcess(42);
}
