/*
 * x64 のアプリがメモリの DC の写像を置いて読む関数の縦断シナリオ: 原点・伸幅・世界の変換と、点の変換。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値
 * (ハンドル) と、画面の大きさで変わる値を含めない。
 */
#include "out.h"

typedef void *HDC;
typedef struct {
    LONG x, y;
} POINT;
typedef struct {
    LONG cx, cy;
} SIZE2;

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT int WINAPI GetMapMode(HDC dc);
IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
IMPORT int WINAPI GetGraphicsMode(HDC dc);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, SIZE2 *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, SIZE2 *old);
IMPORT BOOL WINAPI GetWindowExtEx(HDC dc, SIZE2 *size);
IMPORT BOOL WINAPI GetViewportExtEx(HDC dc, SIZE2 *size);
IMPORT BOOL WINAPI ScaleWindowExtEx(HDC dc, int xn, int xd, int yn, int yd, SIZE2 *old);
IMPORT BOOL WINAPI ScaleViewportExtEx(HDC dc, int xn, int xd, int yn, int yd, SIZE2 *old);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI SetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI OffsetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI OffsetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetViewportOrgEx(HDC dc, POINT *origin);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, POINT *origin);
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const DWORD *xform);
IMPORT BOOL WINAPI GetWorldTransform(HDC dc, DWORD *xform);
IMPORT BOOL WINAPI ModifyWorldTransform(HDC dc, const DWORD *xform, DWORD mode);
IMPORT BOOL WINAPI CombineTransform(DWORD *out_, const DWORD *first, const DWORD *then);
IMPORT BOOL WINAPI LPtoDP(HDC dc, POINT *points, int count);
IMPORT BOOL WINAPI DPtoLP(HDC dc, POINT *points, int count);

/* 戻り値と、呼んだ後の最後のエラー。 */
static void told(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("  error", error);
    SetLastError(0);
}

static void pair(LONG x, LONG y) {
    line("  x", (DWORD)x);
    line("  y", (DWORD)y);
}

/* 戻り値と、前の点か今の点。呼び出しは `point` へ書く。 */
#define POINTED(name, call)          \
    do {                             \
        point.x = 77, point.y = 77;  \
        told(name, call);            \
        pair(point.x, point.y);      \
    } while (0)

/* 原点を置いて動かし、前の点と今の点を読む。 */
static void origins(HDC dc) {
    POINT point;
    POINTED("SetViewportOrgEx", SetViewportOrgEx(dc, 5, -6, &point));
    POINTED("OffsetViewportOrgEx", OffsetViewportOrgEx(dc, 100, 200, &point));
    POINTED("GetViewportOrgEx", GetViewportOrgEx(dc, &point));
    POINTED("SetWindowOrgEx", SetWindowOrgEx(dc, -7, 8, &point));
    POINTED("OffsetWindowOrgEx", OffsetWindowOrgEx(dc, 300, -400, &point));
    POINTED("GetWindowOrgEx", GetWindowOrgEx(dc, &point));
    told("SetViewportOrgEx.null", SetViewportOrgEx(dc, 1, 2, 0));
    told("SetWindowOrgEx.null", SetWindowOrgEx(dc, 0, 0, 0));
    told("GetViewportOrgEx.null", GetViewportOrgEx(dc, 0));
    told("GetWindowOrgEx.null", GetWindowOrgEx(dc, 0));
}

/* 伸幅を置き、掛け、読む。固定のモードの伸幅は画面の大きさに依るので、置いたモードの値だけを出す。 */
static void extents(HDC dc, int shown) {
    SIZE2 old = {77, 77}, now = {77, 77};
    told("SetWindowExtEx", SetWindowExtEx(dc, 8, 4, &old));
    if (shown) pair(old.cx, old.cy);
    told("SetViewportExtEx", SetViewportExtEx(dc, 31, 13, &old));
    if (shown) pair(old.cx, old.cy);
    told("ScaleWindowExtEx", ScaleWindowExtEx(dc, 3, 1, 5, 2, &old));
    if (shown) pair(old.cx, old.cy);
    told("ScaleViewportExtEx", ScaleViewportExtEx(dc, 3, -1, 5, 3, &old));
    if (shown) pair(old.cx, old.cy);
    told("GetWindowExtEx", GetWindowExtEx(dc, &now));
    if (shown) pair(now.cx, now.cy);
    told("GetViewportExtEx", GetViewportExtEx(dc, &now));
    if (shown) pair(now.cx, now.cy);
}

/* 装置の点と論理の点を往復する。 */
static void points(HDC dc) {
    POINT p[5] = {{4, 2}, {-4, -2}, {12, 6}, {-12, -6}, {0x1000001, -0x1000001}};
    int i;
    told("LPtoDP", LPtoDP(dc, p, 5));
    for (i = 0; i < 5; i++) pair(p[i].x, p[i].y);
    told("DPtoLP", DPtoLP(dc, p, 5));
    for (i = 0; i < 5; i++) pair(p[i].x, p[i].y);
}

static void world(HDC dc) {
    /* 2.0 = 0x40000000, 1.0 = 0x3f800000, 3.0 = 0x40400000, -2.0 = 0xc0000000 */
    static const DWORD move[6] = {0x40000000, 0, 0, 0x3f800000, 0x40400000, 0xc0000000};
    DWORD got[6] = {0}, both[6] = {0};
    int i;
    told("SetWorldTransform.compatible", SetWorldTransform(dc, move));
    told("SetGraphicsMode", SetGraphicsMode(dc, 2));
    told("GetGraphicsMode", GetGraphicsMode(dc));
    told("SetWorldTransform", SetWorldTransform(dc, move));
    told("ModifyWorldTransform", ModifyWorldTransform(dc, move, 2));
    told("GetWorldTransform", GetWorldTransform(dc, got));
    for (i = 0; i < 6; i++) line("  m", got[i]);
    told("CombineTransform", CombineTransform(both, got, move));
    for (i = 0; i < 6; i++) line("  m", both[i]);
    points(dc);
    told("ModifyWorldTransform.reset", ModifyWorldTransform(dc, 0, 1));
    told("SetGraphicsMode", SetGraphicsMode(dc, 1));
}

static void mapping(HDC dc) {
    told("GetMapMode", GetMapMode(dc));
    told("SetMapMode.bad", SetMapMode(dc, 9));
    told("SetGraphicsMode.bad", SetGraphicsMode(dc, 3));
    origins(dc);
    extents(dc, 1);
    points(dc);
    told("SetMapMode", SetMapMode(dc, 2));
    told("GetMapMode", GetMapMode(dc));
    extents(dc, 0);
    told("SetMapMode", SetMapMode(dc, 8));
    extents(dc, 0);
    extents(dc, 1);
    points(dc);
    told("SetMapMode", SetMapMode(dc, 1));
    world(dc);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(0);
    SetLastError(0);
    mapping(dc);
    DeleteDC(dc);
    SetLastError(0);
    mapping(0);
    ExitProcess(42);
}
