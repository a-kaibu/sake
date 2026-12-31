/*
 * EnumObjects が呼び戻しへ渡すペンとブラシの列と答え。DC の色の深さごとに全部を一行ずつ書き、途中で 0 を返したときと
 * 使えない引数の答えを書く。
 */
#include "answer.h"
#include "gdi.h"

typedef int(CALLBACK *GOBJENUMPROC)(LPVOID object, LPARAM data);

IMPORT int WINAPI EnumObjects(HDC dc, int type, GOBJENUMPROC proc, LPARAM data);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);

#define PENS 1
#define BRUSHES 2

static int kind;
static int calls;
static int stop_at;
static int answer_with;

static int CALLBACK visit(LPVOID object, LPARAM data) {
    const DWORD *at = object;
    calls++;
    if (stop_at == 0) {
        words(kind == PENS ? "pen" : "brush", at, kind == PENS ? 4 : 3);
    }
    if (data != 42) {
        put("data differs\r\n");
    }
    if (calls == stop_at) {
        return 0;
    }
    return answer_with + calls;
}

static void list(const char *name, HDC dc, int type, int stop, int answer) {
    DWORD result[3];
    put(name);
    put("\r\n");
    kind = type;
    calls = 0;
    stop_at = stop;
    answer_with = answer;
    SetLastError(MARK);
    result[0] = (DWORD)EnumObjects(dc, type, visit, 42);
    result[1] = GetLastError();
    result[2] = (DWORD)calls;
    words("answer", result, 3);
}

static void both(const char *name, HDC dc) {
    list(name, dc, PENS, 0, 100);
    list(name, dc, BRUSHES, 0, 100);
}

static HBITMAP section(HDC dc, int bits) {
    static BITMAPINFO256 info;
    LPVOID at;
    int i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 8;
    info.header.height = 8;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    for (i = 0; i < 256; i++) {
        info.colors[i].red = (BYTE)i;
        info.colors[i].green = (BYTE)(i / 2);
        info.colors[i].blue = (BYTE)(255 - i);
    }
    return CreateDIBSection(dc, &info, DIB_RGB_COLORS, &at, NULL, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HDC screen = GetDC(NULL);
    HDC memory = CreateCompatibleDC(NULL);
    HBITMAP old;
    static const int depths[] = {1, 4, 8, 16, 24, 32};
    static const char *const names[] = {"dib1", "dib4", "dib8", "dib16", "dib24", "dib32"};
    int i;
    both("screen", screen);
    both("memory", memory);
    for (i = 0; i < 6; i++) {
        HBITMAP made = section(memory, depths[i]);
        old = SelectObject(memory, made);
        both(names[i], memory);
        SelectObject(memory, old);
        DeleteObject(made);
    }
    {
        HBITMAP made = CreateBitmap(4, 4, 1, 32, NULL);
        old = SelectObject(memory, made);
        both("ddb32", memory);
        SelectObject(memory, old);
        DeleteObject(made);
    }
    list("stop.first", screen, PENS, 1, 100);
    list("stop.third", screen, BRUSHES, 3, 100);
    list("returns.zero.later", screen, BRUSHES, 1000000, -1000);
    list("type.zero", screen, 0, 1000000, 100);
    list("type.font", screen, 6, 1000000, 100);
    list("type.bitmap", screen, 7, 1000000, 100);
    list("type.big", screen, 0x10001, 1000000, 100);
    list("null.dc", NULL, PENS, 1000000, 100);
    list("object.dc", (HDC)GetStockObject(WHITE_BRUSH), PENS, 1000000, 100);
    list("null.dc.type.zero", NULL, 0, 1000000, 100);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    ExitProcess(42);
}
