/*
 * GDI+ の描く先 (GpGraphics) を DC とウィンドウから作る関数、描き方の設定、ワールド変換、入れ物、座標の空間の移し替え。
 * 値は REAL のビット列か整数。丸めの向きが出るように、単精度で正確に表せない数を混ぜる。
 */
#include "gdiplus.h"
#include "gdi.h"

int _fltused = 1;

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

IMPORT DWORD WINAPI GdipCreateFromHDC(HDC dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHWND(void *window, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipFlush(GPOBJ g, int intention);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetCompositingMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetCompositingQuality(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetInterpolationMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetSmoothingMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetPixelOffsetMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ g, DWORD v);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ g, DWORD *v);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetTextRenderingHint(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, float v);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipResetPageTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ g, int x, int y);
IMPORT DWORD WINAPI GdipGetRenderingOrigin(GPOBJ g, int *x, int *y);
IMPORT DWORD WINAPI GdipGetDpiX(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipGetDpiY(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipCreateMatrix(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateMatrix2(float m11, float m12, float m21, float m22, float dx, float dy, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ m, REAL *elements);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
IMPORT DWORD WINAPI GdipGetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipMultiplyWorldTransform(GPOBJ g, GPOBJ m, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer(GPOBJ g, const REAL *dst, const REAL *src, int unit, DWORD *state);
IMPORT DWORD WINAPI GdipBeginContainerI(GPOBJ g, const int *dst, const int *src, int unit, DWORD *state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipTransformPoints(GPOBJ g, int to, int from, REAL *points, int count);
IMPORT DWORD WINAPI GdipTransformPointsI(GPOBJ g, int to, int from, int *points, int count);

static GPOBJ g, m;

static void status(const char *name, DWORD st) {
    say(name);
    say("=");
    say_status(st);
    end_line();
}

static void word(DWORD v) {
    say(" ");
    say_hex(v);
}

/* 作る関数の答えと、出力先が触られていないか、NULL か、ポインタか。 */
static void made(const char *name, DWORD st, const GPOBJ *got) {
    say(name);
    say("=");
    say_status(st);
    say(*got == (GPOBJ)UNSET ? " unset" : *got == NULL ? " null" : " made");
    end_line();
}

/* 読み戻せる設定の全てとワールド変換。 */
static void show(const char *name) {
    int v[7] = {0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55}, x = 0x55, y = 0x55, i;
    DWORD contrast = 0x55;
    REAL scale = UNSET, dpi[2] = {UNSET, UNSET}, e[6] = {UNSET, UNSET, UNSET, UNSET, UNSET, UNSET};
    GdipGetCompositingMode(g, &v[0]);
    GdipGetCompositingQuality(g, &v[1]);
    GdipGetInterpolationMode(g, &v[2]);
    GdipGetSmoothingMode(g, &v[3]);
    GdipGetPixelOffsetMode(g, &v[4]);
    GdipGetTextRenderingHint(g, &v[5]);
    GdipGetPageUnit(g, &v[6]);
    GdipGetPageScale(g, &scale);
    GdipGetTextContrast(g, &contrast);
    GdipGetRenderingOrigin(g, &x, &y);
    GdipGetDpiX(g, &dpi[0]);
    GdipGetDpiY(g, &dpi[1]);
    say(name);
    for (i = 0; i < 7; i++) word((DWORD)v[i]);
    word(scale);
    word(contrast);
    word((DWORD)x);
    word((DWORD)y);
    say_words(dpi, 2);
    say(" ");
    say_status(GdipGetWorldTransform(g, m));
    GdipGetMatrixElements(m, e);
    say_words(e, 6);
    end_line();
    gp_flush();
}

static void settings(void) {
    static const REAL SCALES[6] = {0x3f800000u, 0x3eaaaaabu, 0x40490fdbu, 0x00000000u, 0x7f800000u, 0x7fc00000u};
    int v;
    DWORD i;
    for (v = -1; v < 9; v++) {
        say("set");
        word((DWORD)v);
        say(" ");
        say_status(GdipSetCompositingMode(g, v));
        say_status(GdipSetCompositingQuality(g, v));
        say_status(GdipSetInterpolationMode(g, v));
        say_status(GdipSetSmoothingMode(g, v));
        say_status(GdipSetPixelOffsetMode(g, v));
        say_status(GdipSetTextRenderingHint(g, v));
        say_status(GdipSetPageUnit(g, v));
        say_status(GdipSetTextContrast(g, (DWORD)v));
        end_line();
        show(" after");
    }
    for (i = 0; i < 6; i++) {
        say("scale");
        word(SCALES[i]);
        say(" ");
        say_status(GdipSetPageScale(g, as_float(SCALES[i])));
        end_line();
        show(" after");
    }
    status("origin", GdipSetRenderingOrigin(g, -5, 0x7fffffff));
    status("page-reset", GdipResetPageTransform(g));
    show(" after");
    for (v = -1; v < 3; v++) status("flush", GdipFlush(g, v));
}

/* 単精度で正確に表せない移動・拡大・積。 */
static void world(void) {
    GPOBJ by = 0;
    int order;
    GdipCreateMatrix2(as_float(0x3f8ccccdu), as_float(0x3dcccccdu), as_float(0xbeaaaaabu), as_float(0x3fa66666u), as_float(0x4b7fffffu), as_float(0xc0e9999au), &by);
    GdipResetWorldTransform(g);
    for (order = -1; order < 3; order++) {
        status("translate", GdipTranslateWorldTransform(g, as_float(0x3eaaaaabu), as_float(0x4b800001u), order));
        show(" after");
        status("scale-world", GdipScaleWorldTransform(g, as_float(0x3f99999au), as_float(0x40400001u), order));
        show(" after");
        status("multiply", GdipMultiplyWorldTransform(g, by, order));
        show(" after");
    }
    status("multiply-null", GdipMultiplyWorldTransform(g, NULL, 0));
    status("scale-zero", GdipScaleWorldTransform(g, 0, 0, 0));
    status("set", GdipSetWorldTransform(g, by));
    show(" after");
    status("set-null", GdipSetWorldTransform(g, NULL));
    status("get-null", GdipGetWorldTransform(g, NULL));
    status("reset", GdipResetWorldTransform(g));
    show(" after");
    GdipDeleteMatrix(by);
}

/* 空間の全ての組で、REAL と INT の点を移す。 */
static void points(const char *name) {
    int to, from;
    for (to = 0; to < 3; to++) {
        for (from = 0; from < 3; from++) {
            REAL p[6] = {0x3f800000u, 0x40400000u, 0x4b800001u, 0x3eaaaaabu, 0xc2c80001u, 0x40e00000u};
            int q[6] = {1, 3, 16777217, -16777219, -101, 7};
            say(name);
            word((DWORD)to);
            word((DWORD)from);
            say(" ");
            say_status(GdipTransformPoints(g, to, from, p, 3));
            say_words(p, 6);
            say(" ");
            say_status(GdipTransformPointsI(g, to, from, q, 3));
            say_words((const DWORD *)q, 6);
            end_line();
            gp_flush();
        }
    }
}

static void spaces(void) {
    static const REAL SCALES[3] = {0x3f800000u, 0x3fc00000u, 0x3eaaaaabu};
    int unit;
    DWORD i;
    GdipResetWorldTransform(g);
    GdipTranslateWorldTransform(g, as_float(0x40600000u), as_float(0xc0000001u), 0);
    GdipScaleWorldTransform(g, as_float(0x3f99999au), as_float(0x40400001u), 0);
    GdipSetPixelOffsetMode(g, 0);
    for (unit = 1; unit < 7; unit++) {
        for (i = 0; i < 3; i++) {
            status("unit", GdipSetPageUnit(g, unit));
            GdipSetPageScale(g, as_float(SCALES[i]));
            points("moved");
        }
    }
    GdipSetPageUnit(g, 4);
    GdipSetPixelOffsetMode(g, 4);
    points("shifted");
    {
        REAL p[2] = {0x3f800000u, 0x40000000u};
        status("points-null", GdipTransformPoints(g, 0, 2, NULL, 1));
        status("points-none", GdipTransformPoints(g, 0, 2, p, 0));
        status("points-space", GdipTransformPoints(g, 3, 2, p, 1));
        status("points-graphics", GdipTransformPoints(NULL, 0, 2, p, 1));
    }
}

static void containers(void) {
    static const REAL DST[2][4] = {
        {0x41200000u, 0x41a00001u, 0x42c80001u, 0x43480000u},
        {0x3eaaaaabu, 0xc0400000u, 0x4b800001u, 0x3f99999au},
    };
    static const REAL SRC[4] = {0x3f8ccccdu, 0x40400001u, 0x40e00000u, 0x41300000u};
    static const int IDST[4] = {16777217, -3, 100, 200};
    static const int ISRC[4] = {1, 2, 7, 11};
    DWORD saved = 0, held = 0, z = 0x55555555u;
    int unit;
    DWORD i;
    GdipResetPageTransform(g);
    GdipSetPixelOffsetMode(g, 0);
    GdipResetWorldTransform(g);
    status("save", GdipSaveGraphics(g, &saved));
    status("save-null", GdipSaveGraphics(g, NULL));
    GdipSetPageUnit(g, 4);
    GdipSetPageScale(g, as_float(0x3eaaaaabu));
    GdipTranslateWorldTransform(g, as_float(0x3eaaaaabu), as_float(0x4b800001u), 0);
    GdipScaleWorldTransform(g, as_float(0x3f99999au), as_float(0x40400001u), 0);
    status("begin2", GdipBeginContainer2(g, &held));
    show(" in");
    points("inner");
    status("end", GdipEndContainer(g, held));
    show(" out");
    for (unit = -1; unit < 8; unit++) {
        say("unit");
        word((DWORD)unit);
        end_line();
        for (i = 0; i < 2; i++) {
            DWORD inner = 0x55555555u;
            status("begin", GdipBeginContainer(g, DST[i], SRC, unit, &inner));
            if (inner != 0x55555555u) {
                points("real");
                GdipEndContainer(g, inner);
            }
        }
        held = 0x55555555u;
        status("begin-i", GdipBeginContainerI(g, IDST, ISRC, unit, &held));
        if (held != 0x55555555u) {
            points("whole");
            GdipEndContainer(g, held);
        }
    }
    status("begin-null", GdipBeginContainer(g, NULL, SRC, 2, &z));
    word(z);
    end_line();
    status("restore", GdipRestoreGraphics(g, saved));
    show(" after");
}

void entry(void) {
    DWORD token = gp_start();
    HDC dc;
    GPOBJ other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    GdipCreateMatrix(&m);

    other = (GPOBJ)UNSET;
    made("dc-null", GdipCreateFromHDC(NULL, &other), &other);
    other = (GPOBJ)UNSET;
    made("dc-junk", GdipCreateFromHDC((HDC)0x1234, &other), &other);
    status("dc-null-out", GdipCreateFromHDC(dc, NULL));
    other = (GPOBJ)UNSET;
    made("window-junk", GdipCreateFromHWND((void *)0x1234, &other), &other);
    other = (GPOBJ)UNSET;
    made("screen", GdipCreateFromHWND(NULL, &other), &other);
    status("delete-screen", GdipDeleteGraphics(other));
    status("delete-null", GdipDeleteGraphics(NULL));
    made("dc", GdipCreateFromHDC(dc, &g), &g);

    show("fresh");
    settings();
    world();
    spaces();
    containers();

    status("delete", GdipDeleteGraphics(g));
    GdipDeleteMatrix(m);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
