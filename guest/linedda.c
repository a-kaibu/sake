/*
 * LineDDA が呼び戻しへ渡す点の列と答え。短い線は全部の向きと長さを一行ずつ書き、長い線は点の数とまとめた値を書く。
 */
#include "answer.h"
#include "gdi.h"

typedef void(CALLBACK *LINEDDAPROC)(int x, int y, LPARAM data);

IMPORT BOOL WINAPI LineDDA(int x1, int y1, int x2, int y2, LINEDDAPROC proc, LPARAM data);

static int show;
static DWORD count;
static DWORD mixed;
static DWORD seen_data;

static void CALLBACK visit(int x, int y, LPARAM data) {
    seen_data = (DWORD)data;
    count++;
    mixed = (mixed ^ (DWORD)x) * 16777619u;
    mixed = (mixed ^ (DWORD)y) * 16777619u;
    if (show) {
        put(" ");
        put_hex((DWORD)x);
        put(",");
        put_hex((DWORD)y);
    }
}

static void walk(int x1, int y1, int x2, int y2, int each) {
    BOOL answer;
    DWORD error, ends[4];
    show = 0;
    count = 0;
    mixed = 2166136261u;
    ends[0] = (DWORD)x1;
    ends[1] = (DWORD)y1;
    ends[2] = (DWORD)x2;
    ends[3] = (DWORD)y2;
    words("line", ends, 4);
    show = each;
    if (each) {
        put("points:");
    }
    SetLastError(MARK);
    answer = LineDDA(x1, y1, x2, y2, visit, 42);
    error = GetLastError();
    if (each) {
        put("\r\n");
    }
    {
        DWORD result[5];
        result[0] = (DWORD)answer;
        result[1] = error;
        result[2] = count;
        result[3] = mixed;
        result[4] = seen_data;
        words("answer", result, 5);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    int dx, dy;
    for (dy = -5; dy <= 5; dy++) {
        for (dx = -5; dx <= 5; dx++) {
            walk(0, 0, dx, dy, 1);
            walk(-3, 7, -3 + dx, 7 + dy, 0);
        }
    }
    walk(0, 0, 17, 7, 1);
    walk(17, 7, 0, 0, 1);
    walk(0, 0, 7, 17, 1);
    walk(5, -2, -12, 4, 1);
    walk(0, 0, 100000, 3, 0);
    walk(0, 0, -3, 100000, 0);
    walk(1000000000, -1000000000, 1000000037, -999999981, 1);
    walk(0x7FFFFFFC, 0, 0x7FFFFFFF, 2, 1);
    walk((int)0x80000000, 0, (int)0x80000003, 2, 1);
    walk((int)0x80000003, 0, (int)0x80000000, 2, 1);
    ANSWER("null.proc", LineDDA(0, 0, 3, 3, NULL, 0));
    ANSWER("null.proc.empty", LineDDA(1, 1, 1, 1, NULL, 0));
    ExitProcess(42);
}
