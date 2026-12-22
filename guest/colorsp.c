/*
 * 論理的な色空間の縦断シナリオ (gdi32 の CreateColorSpaceA・CreateColorSpaceW・GetColorSpace・SetColorSpace・
 * GetLogColorSpaceA・GetLogColorSpaceW・DeleteColorSpace)。
 *
 * - LOGCOLORSPACE の見出し (署名・版・大きさ) と種類と意図の確かめ方、読み戻した値、大きさの足りない入れ物。
 * - DC の始めの色空間、選んだままの色空間を消す、標準の色空間 (GetStockObject の 20) を消す。
 */
#include "answer.h"
#include "lowhandle.h"
#include "paint.h"

#define SIGNATURE 0x50534F43u
#define VERSION 0x400u
#define HEAD 17
#define LENGTH_A (HEAD * 4 + 260)
#define LENGTH_W (HEAD * 4 + 520)
#define LCS_CALIBRATED_RGB 0u
#define LCS_SRGB 0x73524742u
#define LCS_WINDOWS 0x57696E20u

IMPORT HANDLE WINAPI CreateColorSpaceA(const void *space);
IMPORT HANDLE WINAPI CreateColorSpaceW(const void *space);
IMPORT HANDLE WINAPI GetColorSpace(HDC dc);
IMPORT HANDLE WINAPI SetColorSpace(HDC dc, HANDLE space);
IMPORT BOOL WINAPI GetLogColorSpaceA(HANDLE space, void *out, DWORD size);
IMPORT BOOL WINAPI GetLogColorSpaceW(HANDLE space, void *out, DWORD size);
IMPORT BOOL WINAPI DeleteColorSpace(HANDLE space);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT int WINAPI SetICMMode(HDC dc, int mode);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT int WINAPI GetObjectA(HGDIOBJ object, int size, LPVOID out);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int level);

static DWORD space[LENGTH_W / 4 + 1];
static DWORD got[LENGTH_W / 4 + 1];

static void prepare(DWORD type, DWORD intent, DWORD size) {
    DWORD i;
    for (i = 0; i < sizeof space / 4; i++) {
        space[i] = 0;
    }
    space[0] = SIGNATURE;
    space[1] = VERSION;
    space[2] = size;
    space[3] = type;
    space[4] = intent;
    for (i = 5; i < HEAD; i++) {
        space[i] = 0x1000u * i + 7;
    }
}

static HANDLE made(const char *name, HANDLE handle) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(handle != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    return handle;
}

#define MADE(name, call) (SetLastError(MARK), made((name), (call)))

static void read_back(HANDLE handle) {
    untouched(got, LENGTH_W / 4 + 1);
    ANSWER(" get.a", GetLogColorSpaceA(handle, got, LENGTH_A));
    words("  head", got, HEAD + 3);
    put("  name=");
    put(*(const BYTE *)(got + HEAD) == 0xEE ? "(untouched)" : (const char *)(got + HEAD));
    put("\r\n");
    line("  last", got[LENGTH_A / 4 - 1]);
    line("  after", got[LENGTH_A / 4]);
    untouched(got, LENGTH_W / 4 + 1);
    ANSWER(" get.w", GetLogColorSpaceW(handle, got, LENGTH_W));
    words("  head", got, HEAD + 3);
    line("  last", got[LENGTH_W / 4 - 1]);
    line("  after", got[LENGTH_W / 4]);
}

static void one(const char *name, DWORD type, DWORD intent, DWORD size) {
    HANDLE handle;
    prepare(type, intent, size);
    handle = MADE(name, CreateColorSpaceA(space));
    if (handle != NULL) {
        read_back(handle);
        ANSWER(" delete", DeleteColorSpace(handle));
    }
}

void entry(void) {
    HDC dc;
    HDC screen;
    HANDLE stock;
    HANDLE first;
    HANDLE second;
    HANDLE old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    screen = GetDC(NULL);
    stock = GetStockObject(20);
    line("stock", stock != NULL);
    read_back(stock);
    line("initial.memory", GetColorSpace(dc) == stock);
    line("initial.screen", GetColorSpace(screen) == stock);
    one("calibrated", LCS_CALIBRATED_RGB, 4, LENGTH_A);
    one("srgb", LCS_SRGB, 2, LENGTH_A);
    one("windows", LCS_WINDOWS, 1, LENGTH_A);
    one("intent8", LCS_SRGB, 8, LENGTH_A);
    one("intent0", LCS_SRGB, 0, LENGTH_A);
    one("intent3", LCS_SRGB, 3, LENGTH_A);
    one("intent16", LCS_SRGB, 16, LENGTH_A);
    one("type1", 1, 4, LENGTH_A);
    one("type.dcmyk", 2, 4, LENGTH_A);
    one("size.short", LCS_SRGB, 4, LENGTH_A - 4);
    one("size.long", LCS_SRGB, 4, LENGTH_W);
    one("size.zero", LCS_SRGB, 4, 0);
    prepare(LCS_SRGB, 4, LENGTH_A);
    space[0] = 0x434F5350u;
    MADE("signature.other", CreateColorSpaceA(space));
    prepare(LCS_SRGB, 4, LENGTH_A);
    space[1] = 0x300;
    MADE("version.other", CreateColorSpaceA(space));
    prepare(LCS_SRGB, 4, LENGTH_A);
    space[HEAD] = 0x2E627361u; /* "asb." */
    first = MADE("named", CreateColorSpaceA(space));
    read_back(first);
    DeleteColorSpace(first);
    prepare(LCS_CALIBRATED_RGB, 4, LENGTH_A);
    space[HEAD] = 0x2E627361u;
    first = MADE("named.calibrated", CreateColorSpaceA(space));
    read_back(first);
    DeleteColorSpace(first);
    prepare(LCS_CALIBRATED_RGB, 4, LENGTH_W);
    space[HEAD] = 0x00620061u;
    first = MADE("named.calibrated.wide", CreateColorSpaceW(space));
    read_back(first);
    DeleteColorSpace(first);
    prepare(LCS_SRGB, 4, LENGTH_W);
    first = MADE("wide", CreateColorSpaceW(space));
    read_back(first);
    prepare(LCS_SRGB, 4, LENGTH_A);
    MADE("wide.shortsize", CreateColorSpaceW(space));

    ANSWER("type", GetObjectType(first));
    ANSWER("get.short", GetLogColorSpaceA(first, got, LENGTH_A - 1));
    ANSWER("get.wide.short", GetLogColorSpaceW(first, got, LENGTH_W - 1));
    ANSWER("get.long", GetLogColorSpaceA(first, got, LENGTH_W));
    ANSWER("get.null", GetLogColorSpaceA(NULL, got, LENGTH_A));
    ANSWER("get.brush", GetLogColorSpaceA(GetStockObject(0), got, LENGTH_A));

    prepare(LCS_CALIBRATED_RGB, 4, LENGTH_A);
    LOW_HANDLE(second, CreateColorSpaceA(space));
    SetLastError(MARK);
    old = SetColorSpace(dc, first);
    answered("set.old_is_stock", old == stock);
    ANSWER("current.is_first", GetColorSpace(dc) == first);
    ANSWER("save", SaveDC(dc));
    SetLastError(MARK);
    old = SetColorSpace(dc, second);
    answered("set.old_is_first", old == first);
    ANSWER("restore", RestoreDC(dc, -1));
    ANSWER("restored.is_first", GetColorSpace(dc) == first);
    ANSWER("set.null", (DWORD)SetColorSpace(dc, NULL));
    ANSWER("set.brush", (DWORD)SetColorSpace(dc, GetStockObject(0)));
    ANSWER("set.nulldc", (DWORD)SetColorSpace(NULL, first));
    ANSWER("get.nulldc", (DWORD)GetColorSpace(NULL));
    ANSWER("object.0", GetObjectA(first, 0, got));
    ANSWER("object.124", GetObjectA(first, 124, got));
    ANSWER("object.null", GetObjectA(first, 0, NULL));
    ANSWER("object.type", GetCurrentObject(dc, 14) == first);
    ANSWER("delete.selected", DeleteColorSpace(first));
    ANSWER("delete.selected.type", GetObjectType(first));
    ANSWER("delete.selected.current", GetColorSpace(dc) == first);
    SetLastError(MARK);
    old = SetColorSpace(dc, stock);
    answered("set.back.old_is_first", old == first);
    SetLastError(MARK);
    old = SetColorSpace(dc, stock);
    answered("set.stock.again", old == stock);
    SetLastError(MARK);
    old = SetColorSpace(dc, second);
    answered("set.second", old == stock);
    SetLastError(MARK);
    old = SetColorSpace(dc, second);
    answered("set.second.again", old == second);
    ANSWER("icm.on", SetICMMode(dc, 2));
    SetLastError(MARK);
    old = SetColorSpace(dc, stock);
    answered("set.stock.icm", old == second);
    SetLastError(MARK);
    old = SetColorSpace(dc, second);
    answered("set.second.icm", old == stock);
    ANSWER("icm.off", SetICMMode(dc, 1));
    SetLastError(MARK);
    old = SetColorSpace(dc, stock);
    answered("set.stock.last", old == second);
    ANSWER("delete.unselected", DeleteColorSpace(first));
    ANSWER("delete.again", DeleteColorSpace(first));
    ANSWER("set.deleted", (DWORD)SetColorSpace(dc, first));
    ANSWER("get.deleted", GetLogColorSpaceA(first, got, LENGTH_A));
    ANSWER("delete.object", DeleteObject(second));
    ANSWER("delete.stock", DeleteColorSpace(stock));
    ANSWER("delete.null", DeleteColorSpace(NULL));
    ANSWER("delete.brush", DeleteColorSpace(GetStockObject(0)));

    /* SelectObject での選択と、選んだままの DeleteObject。 */
    prepare(LCS_CALIBRATED_RGB, 4, LENGTH_A);
    first = CreateColorSpaceA(space);
    LOW_HANDLE(second, CreateColorSpaceA(space));
    SetLastError(MARK);
    old = SelectObject(dc, first);
    answered("select.old_is_stock", old == stock);
    SetLastError(MARK);
    old = SelectObject(dc, second);
    answered("select.old_is_first", old == first);
    ANSWER("select.current_is_second", GetColorSpace(dc) == second);
    SetLastError(MARK);
    old = SelectObject(dc, second);
    answered("select.again", old == second);
    ANSWER("deleted.object", DeleteObject(first));
    ANSWER("deleted.type", GetObjectType(first));
    ANSWER("deleted.object.again", DeleteObject(first));
    SetLastError(MARK);
    old = SelectObject(dc, first);
    answered("deleted.select", old != NULL);
    ANSWER("held.object", DeleteObject(second));
    ANSWER("held.type", GetObjectType(second));
    ANSWER("held.current", GetColorSpace(dc) == second);
    ANSWER("held.read", GetLogColorSpaceA(second, got, LENGTH_A));
    ANSWER("held.object.again", DeleteObject(second));
    SetLastError(MARK);
    old = SelectObject(dc, stock);
    answered("held.back", old == second);
    ANSWER("held.unselected", DeleteObject(second));
    ANSWER("held.unselected.type", GetObjectType(second));
    ReleaseDC(NULL, screen);
    DeleteDC(dc);
    ExitProcess(42);
}
