/*
 * x64 のアプリがメモリの DC の属性を置いて読む関数の縦断シナリオ: 置く関数は前の値、読む関数は置いた値を返す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル) を含めない。
 */
#include "out.h"

typedef void *HDC;
typedef struct {
    LONG x, y;
} POINT;

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT DWORD WINAPI SetBkColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI GetBkColor(HDC dc);
IMPORT DWORD WINAPI SetTextColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI GetTextColor(HDC dc);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT int WINAPI GetROP2(HDC dc);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT int WINAPI GetStretchBltMode(HDC dc);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
IMPORT int WINAPI GetPolyFillMode(HDC dc);
IMPORT DWORD WINAPI SetTextAlign(HDC dc, DWORD align);
IMPORT DWORD WINAPI GetTextAlign(HDC dc);
IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);
IMPORT int WINAPI GetTextCharacterExtra(HDC dc);
IMPORT int WINAPI SetArcDirection(HDC dc, int direction);
IMPORT int WINAPI GetArcDirection(HDC dc);
IMPORT DWORD WINAPI SetDCBrushColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI GetDCBrushColor(HDC dc);
IMPORT DWORD WINAPI SetDCPenColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI GetDCPenColor(HDC dc);
IMPORT DWORD WINAPI SetLayout(HDC dc, DWORD layout);
IMPORT DWORD WINAPI GetLayout(HDC dc);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetBrushOrgEx(HDC dc, POINT *origin);

/* 戻り値と、呼んだ後の最後のエラー。 */
static void told(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("  error", error);
    SetLastError(0);
}

/* 作ったときの値、置いたときの前の値、読んだ値。 */
static void attributes(HDC dc) {
    told("GetBkColor", GetBkColor(dc));
    told("SetBkColor", SetBkColor(dc, 0x00123456));
    told("GetBkColor", GetBkColor(dc));
    told("GetTextColor", GetTextColor(dc));
    told("SetTextColor", SetTextColor(dc, 0x01000002));
    told("GetTextColor", GetTextColor(dc));
    told("GetBkMode", GetBkMode(dc));
    told("SetBkMode", SetBkMode(dc, 1));
    told("GetBkMode", GetBkMode(dc));
    told("GetROP2", GetROP2(dc));
    told("SetROP2", SetROP2(dc, 7));
    told("GetROP2", GetROP2(dc));
    told("GetStretchBltMode", GetStretchBltMode(dc));
    told("SetStretchBltMode", SetStretchBltMode(dc, 3));
    told("GetStretchBltMode", GetStretchBltMode(dc));
    told("GetPolyFillMode", GetPolyFillMode(dc));
    told("SetPolyFillMode", SetPolyFillMode(dc, 2));
    told("GetPolyFillMode", GetPolyFillMode(dc));
    told("GetTextAlign", GetTextAlign(dc));
    told("SetTextAlign", SetTextAlign(dc, 6));
    told("GetTextAlign", GetTextAlign(dc));
    told("GetTextCharacterExtra", GetTextCharacterExtra(dc));
    told("SetTextCharacterExtra", SetTextCharacterExtra(dc, -3));
    told("GetTextCharacterExtra", GetTextCharacterExtra(dc));
    told("GetArcDirection", GetArcDirection(dc));
    told("SetArcDirection 2", SetArcDirection(dc, 2));
    told("SetArcDirection 3", SetArcDirection(dc, 3));
    told("GetArcDirection", GetArcDirection(dc));
    told("GetDCBrushColor", GetDCBrushColor(dc));
    told("SetDCBrushColor", SetDCBrushColor(dc, 0x00ABCDEF));
    told("GetDCBrushColor", GetDCBrushColor(dc));
    told("GetDCPenColor", GetDCPenColor(dc));
    told("SetDCPenColor", SetDCPenColor(dc, 0x00010203));
    told("GetDCPenColor", GetDCPenColor(dc));
    told("GetLayout", GetLayout(dc));
    told("SetLayout", SetLayout(dc, 8));
    told("GetLayout", GetLayout(dc));
}

/* ブラシの原点は前の点を書いてから替える。 */
static void origin(HDC dc) {
    POINT old = {77, 77};
    told("SetBrushOrgEx", SetBrushOrgEx(dc, 3, -4, &old));
    line("  old.x", old.x);
    line("  old.y", old.y);
    told("GetBrushOrgEx", GetBrushOrgEx(dc, &old));
    line("  now.x", old.x);
    line("  now.y", old.y);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(0);
    SetLastError(0);
    attributes(dc);
    origin(dc);
    DeleteDC(dc);
    SetLastError(0);
    attributes(0);
    ExitProcess(42);
}
