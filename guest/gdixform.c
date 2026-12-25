/*
 * GDI の座標変換: マッピングモード・伸幅・世界の変換・LPtoDP の丸めを測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT int WINAPI GetMapMode(HDC dc);
IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
IMPORT int WINAPI GetGraphicsMode(HDC dc);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *out);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *out);
IMPORT BOOL WINAPI GetWindowExtEx(HDC dc, void *out);
IMPORT BOOL WINAPI GetViewportExtEx(HDC dc, void *out);
IMPORT BOOL WINAPI ScaleWindowExtEx(HDC dc, int xn, int xd, int yn, int yd, void *out);
IMPORT BOOL WINAPI ScaleViewportExtEx(HDC dc, int xn, int xd, int yn, int yd, void *out);
IMPORT BOOL WINAPI LPtoDP(HDC dc, void *pts, int count);
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const void *xform);
IMPORT BOOL WINAPI GetWorldTransform(HDC dc, void *xform);
IMPORT BOOL WINAPI ModifyWorldTransform(HDC dc, const void *xform, DWORD mode);
IMPORT BOOL WINAPI CombineTransform(void *out, const void *a, const void *b);

typedef struct { LONG cx, cy; } SIZE2;
typedef struct { LONG x, y; } POINT2;

static void line2(const char *tag, DWORD a, DWORD b) {
    put(tag);
    put("=");
    put_hex(a);
    put(" ");
    put_hex(b);
    put("\r\n");
}

IMPORT BOOL WINAPI GetViewportOrgEx(HDC dc, void *out);
IMPORT BOOL WINAPI DPtoLP(HDC dc, void *pts, int count);

/* 呼び出しの戻り値と最後のエラー。呼ぶ前に 1234 を置き、変えない呼び出しは 1234 のまま。 */
#define ERRS(tag, call)                        \
    do {                                       \
        DWORD got_;                            \
        SetLastError(1234);                    \
        got_ = (DWORD)(call);                  \
        line2(tag, got_, GetLastError());      \
    } while (0)

void entry(void) {
    HDC dc;
    SIZE2 sz;
    POINT2 pt;
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);

    /* マッピングモード: 既定は 1、固定モードでは伸幅が決まる */
    line2("map.default", (DWORD)GetMapMode(dc), 0);
    line2("map.set2", (DWORD)SetMapMode(dc, 2), 0);
    /* 固定モードの伸幅の値は画面の大きさに依るので測らない。
       据えても変わらないことだけ確かめる: 既定と同じかどうかではなく 5x5 でないことで。 */
    line2("map2.setwext", (DWORD)SetWindowExtEx(dc, 5, 5, NULL), 0);
    GetWindowExtEx(dc, &sz);
    line2("map2.notfive", (DWORD)(sz.cx != 5 || sz.cy != 5), 0);
    line2("map.bad", (DWORD)SetMapMode(dc, 9), 0);
    line2("map.text", (DWORD)SetMapMode(dc, 1), 0);

    /* MM_ANISOTROPIC: 伸幅を据える */
    SetMapMode(dc, 8);
    line2("aniso.setwext", (DWORD)SetWindowExtEx(dc, 8, 4, NULL), 0);
    sz.cx = -1; sz.cy = -1;
    line2("aniso.setwext.ret", (DWORD)SetWindowExtEx(dc, 8, 4, &sz), 0);
    line2("aniso.wext.old", (DWORD)sz.cx, (DWORD)sz.cy);
    line2("aniso.zero.x", (DWORD)SetWindowExtEx(dc, 0, 5, NULL), 0);
    line2("aniso.zero.y", (DWORD)SetWindowExtEx(dc, 5, 0, NULL), 0);
    SetWindowExtEx(dc, 8, 4, NULL);
    SetViewportExtEx(dc, 1, 1, NULL);

    /* LPtoDP の丸め: 半は上へ。x は 1/8 にスケール — 4.5/8=0.5625→1 ではなく…
       素直に (-9,-7) 系の半端を使う: 伸幅 8x4 に 1x1 なので x = x/8 */
    {
        POINT2 pts[4];
        pts[0].x = 4; pts[0].y = 2;   /* x 0.5 → 1 (半は上) */
        pts[1].x = -4; pts[1].y = -2; /* x -0.5 → 0 (半は上) */
        pts[2].x = 12; pts[2].y = 6;  /* x 1.5 → 2 */
        pts[3].x = -12; pts[3].y = -6;/* x -1.5 → -1 */
        LPtoDP(dc, pts, 4);
        line2("lptodp.p0", (DWORD)pts[0].x, (DWORD)pts[0].y);
        line2("lptodp.p1", (DWORD)pts[1].x, (DWORD)pts[1].y);
        line2("lptodp.p2", (DWORD)pts[2].x, (DWORD)pts[2].y);
        line2("lptodp.p3", (DWORD)pts[3].x, (DWORD)pts[3].y);
    }

    /* ScaleViewportExtEx: 切り捨てと検証 */
    SetViewportExtEx(dc, 31, 13, NULL);
    sz.cx = -1; sz.cy = -1;
    line2("scale.trunc", (DWORD)ScaleViewportExtEx(dc, 3, -1, 5, 3, &sz), 0);
    GetViewportExtEx(dc, &sz);
    line2("scale.trunc.now", (DWORD)sz.cx, (DWORD)sz.cy);
    SetViewportExtEx(dc, 41, 1, NULL);
    sz.cx = -1; sz.cy = -1;
    line2("scale.zeroresult", (DWORD)ScaleViewportExtEx(dc, 3, 4, 1, 4, &sz), 0);
    line2("scale.zeroresult.old", (DWORD)sz.cx, (DWORD)sz.cy);
    sz.cx = -1; sz.cy = -1;
    line2("scale.zerodiv", (DWORD)ScaleViewportExtEx(dc, -2, 0, 4, 0, &sz), 0);
    line2("scale.zerodiv.old", (DWORD)sz.cx, (DWORD)sz.cy);

    /* MM_ISOTROPIC: 両方を据えると調整される */
    SetMapMode(dc, 7);
    SetWindowExtEx(dc, -67, 221, NULL);
    SetViewportExtEx(dc, 87, 228, NULL);
    GetViewportExtEx(dc, &sz);
    line2("iso.vext", (DWORD)sz.cx, (DWORD)sz.cy);

    /* 世界の変換: GM_COMPATIBLE では据えられない。
       float は __fltused を避けるため dword のビットパターンで書く。
       2.0 = 0x40000000, 1.0 = 0x3f800000, 3.0 = 0x40400000, -2.0 = 0xc0000000 */
    {
        static const DWORD ident[6] = {0x3f800000, 0, 0, 0x3f800000, 0, 0};
        static const DWORD move[6] = {0x40000000, 0, 0, 0x3f800000, 0x40400000, 0xc0000000};
        DWORD out_x[6];
        POINT2 pts[1];
        line2("world.compat", (DWORD)SetWorldTransform(dc, move), 0);
        line2("gmode.set", (DWORD)SetGraphicsMode(dc, 2), 0);
        line2("world.adv", (DWORD)SetWorldTransform(dc, move), 0);
        line2("world.get", (DWORD)GetWorldTransform(dc, out_x), 0);
        line2("world.bits", out_x[0], out_x[4]);
        /* GM_COMPATIBLE に戻しても LPtoDP には掛かる */
        SetGraphicsMode(dc, 1);
        SetMapMode(dc, 1);
        pts[0].x = -9; pts[0].y = -7;
        LPtoDP(dc, pts, 1);
        line2("world.compatlptodp", (DWORD)pts[0].x, (DWORD)pts[0].y);
        /* ModifyWorldTransform: 単位行列に戻す */
        line2("world.mwtident", (DWORD)ModifyWorldTransform(dc, ident, 1), 0);
        line2("world.mwtleft", (DWORD)ModifyWorldTransform(dc, move, 2), 0);
        line2("world.mwtright", (DWORD)ModifyWorldTransform(dc, move, 3), 0);
        line2("world.mwtbad", (DWORD)ModifyWorldTransform(dc, move, 4), 0);

        /* CombineTransform: 行ベクトルの積。
           17.0 = 0x41880000, 19.0 = 0x41980000, 23.0 = 0x41b80000, 29.0 = 0x41e80000,
           31.0 = 0x41f80000, 37.0 = 0x42140000, 2.0/3.0/5.0/7.0/11.0/13.0 = 下記 */
        {
            DWORD c[6];
            static const DWORD a[6] = {0x40000000, 0x40400000, 0x40a00000, 0x40e00000, 0x41300000, 0x41500000};
            static const DWORD b[6] = {0x41880000, 0x41980000, 0x41b80000, 0x41e80000, 0x41f80000, 0x42140000};
            line2("combine.ret", (DWORD)CombineTransform(c, a, b), 0);
            /* c11 = 2*17+3*23 = 103 = 0x42ce0000, cdx = 11*17+13*23+31 = 517 = 0x44014000 */
            line2("combine.c11", c[0], c[4]);
            line2("combine.null", (DWORD)CombineTransform(NULL, a, b), 0);
        }
    }

    /* NULL の DC と NULL の引数 */
    ERRS("null.setmapmode", SetMapMode(NULL, 2));
    ERRS("null.getmapmode", GetMapMode(NULL));
    ERRS("null.setgmode", SetGraphicsMode(NULL, 2));
    ERRS("null.getgmode", GetGraphicsMode(NULL));
    ERRS("null.setwext", SetWindowExtEx(NULL, 5, 5, NULL));
    ERRS("null.getwext", GetWindowExtEx(NULL, &sz));
    ERRS("null.scalewext", ScaleWindowExtEx(NULL, 1, 1, 1, 1, NULL));
    ERRS("null.setvorg", SetViewportOrgEx(NULL, 1, 1, NULL));
    ERRS("null.getvorg", GetViewportOrgEx(NULL, &pt));
    ERRS("null.lptodp", LPtoDP(NULL, &pt, 1));
    ERRS("null.dptolp", DPtoLP(NULL, &pt, 1));
    ERRS("null.setworld", SetWorldTransform(NULL, NULL));
    ERRS("null.setworld.matrix", SetWorldTransform(dc, NULL));
    ERRS("null.getworld", GetWorldTransform(dc, NULL));
    ERRS("null.modworld", ModifyWorldTransform(dc, NULL, 2));
    ERRS("null.combine", CombineTransform(NULL, NULL, NULL));
    ERRS("count.zero", LPtoDP(dc, &pt, 0));
    ERRS("null.setvext", SetViewportExtEx(NULL, 5, 5, NULL));
    ERRS("null.getvext", GetViewportExtEx(NULL, &sz));
    ERRS("null.scalevext", ScaleViewportExtEx(NULL, 1, 1, 1, 1, NULL));
    ERRS("null.getworld.dc", GetWorldTransform(NULL, NULL));
    ERRS("null.modworld.dc", ModifyWorldTransform(NULL, NULL, 1));
    ERRS("null.modworld.mode", ModifyWorldTransform(dc, NULL, 4));
    ERRS("null.getwext.out", GetWindowExtEx(dc, NULL));
    SetGraphicsMode(dc, 2);
    {
        static const DWORD unit[6] = {0x3f800000, 0, 0, 0x3f800000, 0, 0};
        static const DWORD twice[6] = {0x40000000, 0, 0, 0x40000000, 0, 0};
        DWORD got[6];
        ERRS("mode.set", ModifyWorldTransform(dc, twice, 4));
        GetWorldTransform(dc, got);
        line2("mode.set.now", got[0], got[4]);
        ERRS("mode.five", ModifyWorldTransform(dc, unit, 5));
        ERRS("mode.zero", ModifyWorldTransform(dc, unit, 0));
        ModifyWorldTransform(dc, unit, 1);
    }
    SetGraphicsMode(dc, 1);

    /* MM_ANISOTROPIC の 0 の伸幅を、前の伸幅を受け取る SIZE の有り無しで比べる */
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 8, 4, NULL);
    ERRS("zero.null", SetWindowExtEx(dc, 0, 5, NULL));
    sz.cx = -1; sz.cy = -1;
    ERRS("zero.out", SetWindowExtEx(dc, 0, 5, &sz));
    line2("zero.out.old", (DWORD)sz.cx, (DWORD)sz.cy);
    ERRS("zero.viewport", SetViewportExtEx(dc, 5, 0, NULL));
    GetWindowExtEx(dc, &sz);
    line2("zero.kept", (DWORD)sz.cx, (DWORD)sz.cy);

    DeleteDC(dc);
    put("gdixform: end\r\n");
    ExitProcess(42);
}
