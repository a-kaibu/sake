/*
 * GDI の破線のペンの位相の規則の縦断シナリオ: 呼び出しをまたぐ持ち越し・線分の間の連続・
 * 多角形と矩形の枠の位相の始まり・弧と曲線も破線になること・図形の後の線が続く所。
 *
 * 白い面に PS_DASH (18 点灯・6 消灯) の黒いペンで引き、面の画素を x/. で写す。
 * 背景は TRANSPARENT — 消灯の画素は白いまま残る。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Polyline(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Arc(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Chord(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT DWORD WINAPI SetBkColor(HDC dc, DWORD color);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Pie(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI ArcTo(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyPolyline(HDC dc, const void *points, const DWORD *counts, DWORD polylines);
IMPORT BOOL WINAPI PolyPolygon(HDC dc, const void *points, const int *counts, int polygons);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);

static BITMAPINFO256 info;

static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

/* 面の画素を、白なら . 、黒なら x 、他の色なら o で写す。64x64 の面で、行は下から上 (DIB の並び)。 */
static void dump(DWORD *dp, int x0, int y0, int x1, int y1, const char *tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put(tag);
        put(".");
        put_hex((DWORD)y);
        put(" ");
        for (x = x0; x <= x1; x++) {
            DWORD at = dp[(63 - y) * 64 + x];
            put(at == 0x00FFFFFFu ? "." : at == 0 ? "x" : "o");
        }
        put("\r\n");
    }
}

static void clear(DWORD *dp) {
    int i;
    for (i = 0; i < 64 * 64; i++) {
        dp[i] = 0x00FFFFFFu;
    }
}

/* 面を消し、位相 4 で位置 (6,2) にする。 */
static void lead(HDC dc, DWORD *dp) {
    clear(dp);
    MoveToEx(dc, 2, 2, NULL);
    LineTo(dc, 6, 2);
}

/* 面を消し、位置を (6,2) へ動かしただけにする。 */
static void moved(HDC dc, DWORD *dp) {
    clear(dp);
    MoveToEx(dc, 2, 2, NULL);
    LineTo(dc, 6, 2);
    MoveToEx(dc, 6, 2, NULL);
}

/* 直前の描画が残した位相を、続きの 48 画素の線で写す。 */
static void follow(HDC dc, DWORD *dp, const char *tag) {
    static LONG at[2];
    at[0] = 54;
    at[1] = 2;
    PolylineTo(dc, at, 1);
    dump(dp, 6, 2, 53, 2, tag);
}

/* 位相 4 の後の図形と、それが残した位相。 */
static void shapes(HDC dc, DWORD *dp) {
    static LONG quad[8] = {4, 20, 30, 20, 30, 40, 4, 40};
    static LONG curve[8] = {4, 40, 20, 10, 40, 60, 60, 20};
    static LONG two[12] = {4, 20, 30, 20, 17, 40, 34, 20, 60, 20, 47, 40};
    static DWORD lines[2] = {3, 3};
    static int loops[2] = {3, 3};
    lead(dc, dp);
    Rectangle(dc, 4, 20, 30, 31);
    follow(dc, dp, "rect");
    dump(dp, 4, 20, 31, 31, "rect.px");
    lead(dc, dp);
    Rectangle(dc, 4, 20, 5, 31);
    follow(dc, dp, "rectthin");
    lead(dc, dp);
    Rectangle(dc, 4, 20, 4, 31);
    follow(dc, dp, "rectnone");
    lead(dc, dp);
    Polygon(dc, quad, 4);
    follow(dc, dp, "polygon");
    lead(dc, dp);
    Ellipse(dc, 4, 20, 50, 45);
    follow(dc, dp, "ellipse");
    dump(dp, 4, 20, 50, 45, "ellipse.px");
    lead(dc, dp);
    RoundRect(dc, 4, 20, 50, 45, 14, 10);
    follow(dc, dp, "round");
    dump(dp, 4, 20, 50, 45, "round.px");
    lead(dc, dp);
    Pie(dc, 4, 20, 50, 45, 50, 20, 4, 30);
    follow(dc, dp, "pie");
    dump(dp, 4, 20, 50, 45, "pie.px");
    lead(dc, dp);
    PolyBezier(dc, curve, 4);
    follow(dc, dp, "bezier");
    dump(dp, 4, 20, 60, 40, "bezier.px");
    lead(dc, dp);
    PolyPolyline(dc, two, lines, 2);
    follow(dc, dp, "polypolyline");
    dump(dp, 4, 20, 60, 40, "polypolyline.px");
    lead(dc, dp);
    PolyPolygon(dc, two, loops, 2);
    follow(dc, dp, "polypolygon");
    dump(dp, 4, 20, 60, 40, "polypolygon.px");
    lead(dc, dp);
    ArcTo(dc, 4, 20, 50, 45, 50, 20, 4, 30);
    dump(dp, 4, 2, 50, 45, "arcto.px");
    PolylineTo(dc, quad, 1);
    dump(dp, 0, 20, 30, 40, "arcto.next");
    lead(dc, dp);
    PolyBezierTo(dc, curve + 2, 3);
    dump(dp, 4, 2, 60, 40, "bezierto.px");
}

/* 位置を動かした直後の図形が残した位相。 */
static void after_move(HDC dc, DWORD *dp) {
    static LONG quad[8] = {4, 20, 30, 20, 30, 40, 8, 40};
    static LONG curve[8] = {4, 40, 20, 10, 40, 60, 60, 20};
    static DWORD lines[1] = {4};
    static int loops[1] = {4};
    moved(dc, dp);
    Rectangle(dc, 4, 20, 30, 31);
    follow(dc, dp, "moved.rect");
    moved(dc, dp);
    Rectangle(dc, 4, 20, 30, 31);
    Rectangle(dc, 4, 20, 14, 25);
    follow(dc, dp, "moved.rects");
    moved(dc, dp);
    Rectangle(dc, 4, 20, 30, 31);
    Ellipse(dc, 4, 20, 50, 45);
    follow(dc, dp, "moved.rectellipse");
    moved(dc, dp);
    Polyline(dc, quad, 4);
    follow(dc, dp, "moved.polyline");
    moved(dc, dp);
    Polygon(dc, quad, 4);
    follow(dc, dp, "moved.polygon");
    moved(dc, dp);
    PolyPolyline(dc, quad, lines, 1);
    follow(dc, dp, "moved.polypolyline");
    moved(dc, dp);
    PolyPolygon(dc, quad, loops, 1);
    follow(dc, dp, "moved.polypolygon");
    moved(dc, dp);
    Ellipse(dc, 4, 20, 50, 45);
    follow(dc, dp, "moved.ellipse");
    moved(dc, dp);
    RoundRect(dc, 4, 20, 50, 45, 14, 10);
    follow(dc, dp, "moved.round");
    moved(dc, dp);
    RoundRect(dc, 4, 20, 30, 31, 0, 0);
    follow(dc, dp, "moved.roundflat");
    moved(dc, dp);
    Arc(dc, 4, 20, 50, 45, 50, 20, 4, 30);
    follow(dc, dp, "moved.arc");
    moved(dc, dp);
    Chord(dc, 4, 20, 50, 45, 50, 20, 4, 30);
    follow(dc, dp, "moved.chord");
    moved(dc, dp);
    Pie(dc, 4, 20, 50, 45, 50, 20, 4, 30);
    follow(dc, dp, "moved.pie");
    moved(dc, dp);
    PolyBezier(dc, curve, 4);
    follow(dc, dp, "moved.bezier");
}

void entry(void) {
    HDC dc;
    HBITMAP bmp;
    BYTE *bits = NULL;
    DWORD *dp;
    static LONG plbase[4];
    static LONG plturn[6];
    static LONG plcont[4];
    static LONG pgm[8];
    HGDIOBJ pen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdidash: start\r\n");
    bmp = dib32(64, 64, &bits);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bmp);
    line("setup", bits != NULL);
    if (bits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)bits;
    clear(dp);
    SetBkMode(dc, 1); /* TRANSPARENT — 消灯の画素は塗らない */
    /* 白い実線のブラシ — 白い面の上では塗りは見えず、枠の破線だけが残る */
    SelectObject(dc, CreateSolidBrush(0x00FFFFFFu));
    pen = CreatePen(1, 1, 0); /* PS_DASH 幅 1 黒 */
    SelectObject(dc, pen);

    /* chain: MoveTo(0,4) LineTo(5,4) LineTo(48,4) — 線をまたいで位相が続くか */
    MoveToEx(dc, 0, 4, NULL);
    LineTo(dc, 5, 4);
    LineTo(dc, 48, 4);
    dump(dp, 0, 4, 47, 4, "chain");

    /* chainmove: MoveTo(0,6) LineTo(20,6) MoveTo(24,6) LineTo(48,6) — MoveTo で 0 に戻るか */
    MoveToEx(dc, 0, 6, NULL);
    LineTo(dc, 20, 6);
    MoveToEx(dc, 24, 6, NULL);
    LineTo(dc, 48, 6);
    dump(dp, 0, 6, 47, 6, "chainmove");

    /* plbase: Polyline (2,10)-(50,10) — 折れ線の位相の始まりの基線 */
    plbase[0] = 2; plbase[1] = 10; plbase[2] = 50; plbase[3] = 10;
    Polyline(dc, plbase, 2);
    dump(dp, 2, 10, 49, 10, "plbase");

    /* plturn: Polyline (2,12)-(20,12)-(50,12) — 頂点をまたいで連続するか */
    plturn[0] = 2; plturn[1] = 12; plturn[2] = 20; plturn[3] = 12; plturn[4] = 50; plturn[5] = 12;
    Polyline(dc, plturn, 3);
    dump(dp, 2, 12, 49, 12, "plturn");

    /* plcont: MoveTo(50,2) LineTo(55,2) で位相を進めてから Polyline (2,14)-(50,14) —
       折れ線は DC の位相に続くか、0 から始まるか */
    MoveToEx(dc, 50, 2, NULL);
    LineTo(dc, 55, 2);
    plcont[0] = 2; plcont[1] = 14; plcont[2] = 50; plcont[3] = 14;
    Polyline(dc, plcont, 2);
    dump(dp, 2, 14, 49, 14, "plcont");

    /* pgloop: Polygon (4,18)-(35,18)-(35,29)-(4,29) — 周の位相 (最初の頂点から連続か) */
    pgm[0] = 4; pgm[1] = 18; pgm[2] = 35; pgm[3] = 18; pgm[4] = 35; pgm[5] = 29; pgm[6] = 4; pgm[7] = 29;
    Polygon(dc, pgm, 4);
    dump(dp, 4, 17, 35, 30, "pgloop");

    /* rect: Rectangle(4,34,36,46) — 枠の破線の始まりと向き */
    Rectangle(dc, 4, 34, 36, 46);
    dump(dp, 4, 33, 35, 47, "rect");

    /* pladv: MoveTo(2,52) で位相を 0 に戻してから Polyline (40,58)-(60,58)-(63,58) —
       折れ線が DC の位相を進めるなら、後の LineTo (2,52)-(20,52) の始まりが 0 でなくなる */
    {
        static LONG pladv[6];
        pladv[0] = 40; pladv[1] = 58; pladv[2] = 60; pladv[3] = 58; pladv[4] = 63; pladv[5] = 58;
        MoveToEx(dc, 2, 52, NULL);
        Polyline(dc, pladv, 3);
        LineTo(dc, 20, 52);
        dump(dp, 2, 52, 19, 52, "pladv");
    }

    /* pgadv: MoveTo(2,54) の後に Polygon — 多角形が DC の位相を進めるか */
    {
        static LONG pgadv[6];
        pgadv[0] = 40; pgadv[1] = 60; pgadv[2] = 55; pgadv[3] = 60; pgadv[4] = 47; pgadv[5] = 54;
        MoveToEx(dc, 2, 54, NULL);
        Polygon(dc, pgadv, 3);
        LineTo(dc, 20, 54);
        dump(dp, 2, 54, 19, 54, "pgadv");
    }

    /* rectadv: MoveTo(2,56) の後に Rectangle — 矩形が DC の位相を進めるか */
    MoveToEx(dc, 2, 56, NULL);
    Rectangle(dc, 40, 57, 50, 62);
    LineTo(dc, 20, 56);
    dump(dp, 2, 56, 19, 56, "rectadv");

    /* pltstart: PolylineTo は DC の位相に続くか。MoveTo(2,20) LineTo(6,20) で位相 4・
       位置 (6,20) になってから、PolylineTo で (30,20) まで引く */
    clear(dp);
    MoveToEx(dc, 2, 20, NULL);
    LineTo(dc, 6, 20);
    {
        static LONG plt[2];
        plt[0] = 30; plt[1] = 20;
        PolylineTo(dc, plt, 1);
        dump(dp, 6, 20, 29, 20, "pltstart");
        /* pltback: 続けて LineTo(50,20) — PolylineTo が位相を書き戻すか */
        LineTo(dc, 50, 20);
        dump(dp, 30, 20, 49, 20, "pltback");
    }

    /* arczero: MoveTo で位相を 0 に戻してから Arc — 位相 0 の弧の基線 */
    clear(dp);
    MoveToEx(dc, 2, 2, NULL);
    Arc(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "arczero");

    /* arcstart: LineTo で位相を 4 進めてから Arc — 弧は DC の位相に続くか 0 からか。
       そのまま LineTo(40,2) — 弧が位相を書き戻すかもこの行に出る */
    clear(dp);
    MoveToEx(dc, 2, 2, NULL);
    LineTo(dc, 6, 2);
    Arc(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "arcstart");
    LineTo(dc, 40, 2);
    dump(dp, 6, 2, 39, 2, "arcback");

    /* arcsolid: Arc を実線と破線で引き比べる — 破線の種類を無視するか */
    clear(dp);
    SelectObject(dc, CreatePen(0, 1, 0));
    Arc(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "arcsolid");
    clear(dp);
    SelectObject(dc, pen);
    Arc(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "arcdash");

    /* chordsolid: Chord も同様に */
    clear(dp);
    SelectObject(dc, CreatePen(0, 1, 0));
    Chord(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "chordsolid");
    clear(dp);
    SelectObject(dc, pen);
    Chord(dc, 8, 50, 44, 62, 44, 56, 8, 56);
    dump(dp, 8, 49, 44, 63, "chorddash");

    /* 枠だけの図形と、中も塗る図形。 */
    {
        HGDIOBJ filled = SelectObject(dc, GetStockObject(5)); /* NULL_BRUSH */
        shapes(dc, dp);
        after_move(dc, dp);
        SelectObject(dc, filled);
        shapes(dc, dp);
        after_move(dc, dp);
    }

    /* ペンを選び直した後、PS_NULL の描画の後、SaveDC と RestoreDC の後の位相。 */
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    follow(dc, dp, "otherpen");
    SelectObject(dc, pen);
    lead(dc, dp);
    SelectObject(dc, pen);
    follow(dc, dp, "samepen");
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    SelectObject(dc, pen);
    follow(dc, dp, "backpen");
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    Rectangle(dc, 4, 20, 30, 31);
    SelectObject(dc, pen);
    follow(dc, dp, "backpen.rect");
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    Rectangle(dc, 4, 20, 4, 31);
    SelectObject(dc, pen);
    follow(dc, dp, "backpen.none");
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    PatBlt(dc, 4, 20, 9, 9, 0x00F00021u); /* PATCOPY */
    SelectObject(dc, pen);
    follow(dc, dp, "backpen.patblt");
    lead(dc, dp);
    SelectObject(dc, CreatePen(0, 3, 0));
    LineTo(dc, 6, 40);
    SelectObject(dc, pen);
    LineTo(dc, 54, 40);
    dump(dp, 10, 40, 53, 40, "backpen.wide");
    lead(dc, dp);
    SelectObject(dc, CreatePen(1, 1, 0));
    Rectangle(dc, 4, 20, 30, 31);
    follow(dc, dp, "otherpen.rect");
    SelectObject(dc, pen);
    lead(dc, dp);
    SelectObject(dc, GetStockObject(8)); /* NULL_PEN */
    LineTo(dc, 13, 2);
    SelectObject(dc, pen);
    follow(dc, dp, "nullline");
    lead(dc, dp);
    SelectObject(dc, GetStockObject(8));
    Ellipse(dc, 4, 20, 50, 45);
    SelectObject(dc, pen);
    follow(dc, dp, "nullellipse");
    lead(dc, dp);
    SelectObject(dc, CreatePen(0, 1, 0));
    Ellipse(dc, 4, 20, 50, 45);
    SelectObject(dc, pen);
    follow(dc, dp, "solidellipse");
    lead(dc, dp);
    SaveDC(dc);
    LineTo(dc, 13, 2);
    RestoreDC(dc, -1);
    follow(dc, dp, "restore");
    lead(dc, dp);
    SaveDC(dc);
    SelectObject(dc, CreatePen(2, 1, 0));
    LineTo(dc, 13, 2);
    RestoreDC(dc, -1);
    follow(dc, dp, "restorepen");
    clear(dp);
    MoveToEx(dc, 6, 2, NULL);
    SaveDC(dc);
    Ellipse(dc, 4, 20, 50, 45);
    RestoreDC(dc, -1);
    follow(dc, dp, "restoremoved");

    /* 背景が OPAQUE なら、図形の枠の消灯の画素も背景の色。 */
    SetBkMode(dc, 2);
    SetBkColor(dc, 0x000000FFu);
    clear(dp);
    Ellipse(dc, 4, 20, 50, 45);
    dump(dp, 4, 20, 50, 45, "opaque");

    ExitProcess(42);
}
