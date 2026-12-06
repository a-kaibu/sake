/*
 * DC の状態と色の縦断シナリオ (user32 の GetSysColor、gdi32 の CreateBrushIndirect・UnrealizeObject・SetBkColor・
 * SetBkMode・SetTextColor・SetBrushOrgEx・GetBrushOrgEx・MoveToEx・GetCurrentPositionEx)。吉里吉里2 (VCL の TCanvas) は
 * ビットマップの DC にブラシを作って選び、背景の色と形、ペンの位置を決める。
 *
 * - GetSysColor: 0 から 35 と、範囲の外 (36・0xFF・0x80000000)。
 * - CreateBrushIndirect: BS_SOLID の色 (GetObjectA の LOGBRUSH)、BS_NULL (GetStockObject(NULL_BRUSH) と同じか)。
 * - UnrealizeObject: 作ったブラシ、標準のブラシ、NULL、ブラシでないもの (ペン)。
 * - メモリ DC の始めの背景の色・形・文字の色・ブラシの原点・ペンの位置と、Set の答え (前の値)、正しくない形 (0・3)、
 *   正しくない DC (NULL)。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    LONG x;
    LONG y;
} POINT_PAIR;

typedef struct {
    DWORD style;
    DWORD color;
    DWORD hatch;
} LOG_BRUSH;

IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HANDLE WINAPI CreateBrushIndirect(const LOG_BRUSH *brush);
IMPORT BOOL WINAPI UnrealizeObject(HANDLE object);
IMPORT HANDLE WINAPI GetStockObject(int index);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT HANDLE WINAPI CreatePen(int style, int width, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT int WINAPI SetBkMode(HANDLE dc, int mode);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT BOOL WINAPI SetBrushOrgEx(HANDLE dc, int x, int y, POINT_PAIR *old);
IMPORT BOOL WINAPI GetBrushOrgEx(HANDLE dc, POINT_PAIR *out);
IMPORT BOOL WINAPI MoveToEx(HANDLE dc, int x, int y, POINT_PAIR *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HANDLE dc, POINT_PAIR *out);

#define MARK 1234u
#define NULL_BRUSH 5

static void answer(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void pair(const char *name, BOOL ok, const POINT_PAIR *at) {
    put(name);
    put("=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put(" x=");
    put_hex((DWORD)at->x);
    put(" y=");
    put_hex((DWORD)at->y);
    put("\r\n");
}

void entry(void) {
    HANDLE dc;
    HANDLE solid;
    HANDLE hollow;
    HANDLE pen;
    LOG_BRUSH brush;
    LOG_BRUSH read;
    POINT_PAIR at;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dcstate: start\r\n");
    for (i = 0; i <= 35; i++) {
        char name[12] = "syscolor.00";
        name[9] = (char)('0' + i / 10);
        name[10] = (char)('0' + i % 10);
        SetLastError(MARK);
        answer(name, GetSysColor(i));
    }
    SetLastError(MARK);
    answer("syscolor.36", GetSysColor(36));
    SetLastError(MARK);
    answer("syscolor.ff", GetSysColor(0xFF));
    SetLastError(MARK);
    answer("syscolor.negative", GetSysColor((int)0x80000000u));

    brush.style = 0;
    brush.color = 0x00123456u;
    brush.hatch = 7;
    SetLastError(MARK);
    solid = CreateBrushIndirect(&brush);
    answer("brush.solid", solid != NULL);
    read.style = 0xEEEEEEEEu;
    read.color = 0xEEEEEEEEu;
    read.hatch = 0xEEEEEEEEu;
    SetLastError(MARK);
    answer("brush.solid.object", (DWORD)GetObjectA(solid, sizeof read, &read));
    line("brush.solid.style", read.style);
    line("brush.solid.color", read.color);
    line("brush.solid.hatch", read.hatch);
    brush.style = 1;
    SetLastError(MARK);
    hollow = CreateBrushIndirect(&brush);
    answer("brush.null.is_stock", hollow == GetStockObject(NULL_BRUSH));

    SetLastError(MARK);
    answer("unrealize.brush", (DWORD)UnrealizeObject(solid));
    SetLastError(MARK);
    answer("unrealize.stock", (DWORD)UnrealizeObject(GetStockObject(0)));
    SetLastError(MARK);
    answer("unrealize.null", (DWORD)UnrealizeObject(NULL));
    pen = CreatePen(0, 1, 0);
    SetLastError(MARK);
    answer("unrealize.pen", (DWORD)UnrealizeObject(pen));

    dc = CreateCompatibleDC(NULL);
    SetLastError(MARK);
    answer("bkcolor.first", SetBkColor(dc, 0x00808080u));
    SetLastError(MARK);
    answer("bkcolor.second", SetBkColor(dc, 0x01000003u));
    SetLastError(MARK);
    answer("bkcolor.palette_index", SetBkColor(dc, 0));
    SetLastError(MARK);
    answer("bkcolor.null_dc", SetBkColor(NULL, 0));
    SetLastError(MARK);
    answer("bkmode.first", (DWORD)SetBkMode(dc, 1));
    SetLastError(MARK);
    answer("bkmode.second", (DWORD)SetBkMode(dc, 2));
    SetLastError(MARK);
    answer("bkmode.zero", (DWORD)SetBkMode(dc, 0));
    SetLastError(MARK);
    answer("bkmode.three", (DWORD)SetBkMode(dc, 3));
    SetLastError(MARK);
    answer("bkmode.after", (DWORD)SetBkMode(dc, 2));
    SetLastError(MARK);
    answer("bkmode.null_dc", (DWORD)SetBkMode(NULL, 1));
    SetLastError(MARK);
    answer("textcolor.first", SetTextColor(dc, 0x00FF0000u));
    SetLastError(MARK);
    answer("textcolor.second", SetTextColor(dc, 0));
    SetLastError(MARK);
    answer("textcolor.null_dc", SetTextColor(NULL, 0));

    at.x = 0x7777;
    at.y = 0x7777;
    SetLastError(MARK);
    pair("brushorg.get.first", GetBrushOrgEx(dc, &at), &at);
    SetLastError(MARK);
    pair("brushorg.set", SetBrushOrgEx(dc, 3, -4, &at), &at);
    SetLastError(MARK);
    pair("brushorg.set.again", SetBrushOrgEx(dc, 0, 0, &at), &at);
    SetLastError(MARK);
    answer("brushorg.set.null_old", (DWORD)SetBrushOrgEx(dc, 5, 6, NULL));
    SetLastError(MARK);
    pair("brushorg.get", GetBrushOrgEx(dc, &at), &at);
    SetLastError(MARK);
    answer("brushorg.null_dc", (DWORD)SetBrushOrgEx(NULL, 0, 0, NULL));

    at.x = 0x7777;
    at.y = 0x7777;
    SetLastError(MARK);
    pair("position.first", GetCurrentPositionEx(dc, &at), &at);
    SetLastError(MARK);
    pair("moveto", MoveToEx(dc, 10, -20, &at), &at);
    SetLastError(MARK);
    pair("moveto.again", MoveToEx(dc, 1, 2, &at), &at);
    SetLastError(MARK);
    answer("moveto.null_old", (DWORD)MoveToEx(dc, 7, 8, NULL));
    SetLastError(MARK);
    pair("position", GetCurrentPositionEx(dc, &at), &at);
    SetLastError(MARK);
    answer("moveto.null_dc", (DWORD)MoveToEx(NULL, 0, 0, NULL));

    DeleteDC(dc);
    DeleteObject(solid);
    DeleteObject(pen);
    put("dcstate: exit\r\n");
    ExitProcess(42);
}
