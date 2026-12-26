/*
 * 縦横が同じ拡大と移動の下の GdipDrawString の描く画素と GdipMeasureString の答えを測る。倍率、書体、大きさ、長方形、寄せ方、
 * 文字の滑らかさ、長さの単位の組を通す。
 * 一本で回すには命令が多いので、FIRST_SCALE の番号ごとのゲストに分ける
 * (0〜3 は倍率の番号、4 と 6 は単位がポイントの描く先の、倍率の番号 0〜1 と 2〜3)。
 */
#include "gdiplus.h"
#include "gdipshow.h"
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
int _fltused = 0;
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
static REAL B(float f) { union { float f; REAL r; } u; u.f = f; return u.r; }
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipMeasureString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, REAL *out_rect, int *fitted, int *lines);
static void measured(const char *n, DWORD key, const U16 *t, GPOBJ font, const REAL *at, GPOBJ format) {
    REAL box[4] = {0, 0, 0, 0}; int fitted = 0, lines = 0, i;
    DWORD st = GdipMeasureString(graphics, t, -1, font, at, format, box, &fitted, &lines);
    say(n); say(" "); say_hex(key); say(" "); say_status(st);
    for (i = 0; i < 4; i++) { say(" "); say_hex(box[i]); }
    say(" "); say_hex(fitted); say(" "); say_hex(lines); end_line();
}
#if FIRST_SCALE < 4
static const float EMS[2] = {12, 17};
#endif
#if FIRST_SCALE < 4
static const float BOXES[4][2] = {{0, 0}, {40, 40}, {100, 14}, {30, 100}};
#endif
#if FIRST_SCALE < 4
static const float SHIFTS[3][2] = {{0, 0}, {2, 4}, {-2, -4}};
#endif
void entry(void) {
    static const float SCALES[4] = {2.0f, 3.0f, 1.5f, 0.5f};
    DWORD token; GPOBJ fam[3]; int s, f, e, fmt;
#if FIRST_SCALE < 4
    int b, al, t;
#endif
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = show_start();
    fam[0] = named(u"MS Gothic"); fam[1] = named(u"MS PGothic"); fam[2] = named(u"MS UI Gothic");
    view(128, 96);
#if FIRST_SCALE < 4
    for (s = FIRST_SCALE; s < FIRST_SCALE + 1; s++) for (f = 0; f < 3; f++) for (e = 0; e < 2; e++) for (b = 0; b < 4; b++) for (al = 0; al < 3; al++) for (fmt = 0; fmt < 2; fmt++) {
        float k = SCALES[s], em = EMS[e] * (k >= 3 ? 0.5f : 1.0f);
        float sx, sy, div = k >= 3 ? 0.5f : 1.0f;
        REAL at[4];
        GPOBJ small = new_font(fam[f], B(em));
        GPOBJ format = new_format(fmt, 0);
        DWORD key = s << 20 | f << 16 | e << 12 | b << 8 | al << 4 | fmt;
        t = (b + al) % 3;
        sx = SHIFTS[t][0]; sy = SHIFTS[t][1];
        GdipSetStringFormatAlign(format, al);
        at[0] = B(4 * div); at[1] = B(3 * div); at[2] = B(BOXES[b][0] * div); at[3] = B(BOXES[b][1] * div);
        GdipResetWorldTransform(graphics);
        GdipTranslateWorldTransform(graphics, B(sx), B(sy), 0);
        GdipScaleWorldTransform(graphics, B(k), B(k), 0);
        /* 移動は拡大の後に掛かる */
        one("a", key, 0, u"Ag\u6f22 bc\nd e", small, at, format, 4);
        measured("m", key, u"Ag\u6f22 bc\nd e", small, at, format);
        GdipDeleteFont(small);
    }
#else
    /* 単位がポイントの描く先で、画素とポイントとワールドの単位のフォント */
    GdipSetPageUnit(graphics, 3);
    for (s = FIRST_SCALE - 4; s < FIRST_SCALE - 2; s++) for (f = 0; f < 3; f++) for (e = 0; e < 3; e++) for (fmt = 0; fmt < 6; fmt++) {
        static const int UNITS[3] = {2, 3, 0};
        float k = SCALES[s], div = k >= 3 ? 0.5f : 1.0f;
        REAL at[4];
        GPOBJ font = NULL;
        DWORD key = 0x1000000 | s << 16 | f << 12 | e << 8 | fmt;
        GdipCreateFont(fam[f], B(9 * div), 0, UNITS[e], &font);
        at[0] = B(3 * div); at[1] = B(2 * div); at[2] = 0; at[3] = 0;
        view(WIDTH, HEIGHT);
        GdipResetWorldTransform(graphics);
        GdipScaleWorldTransform(graphics, B(k), B(k), 0);
        one("p", key, 0, u"Ag\u6f22", font, at, new_format(TRUE, NO_CLIP | NO_WRAP), fmt);
        measured("q", key, u"Ag\u6f22", font, at, new_format(FALSE, 0));
        GdipDeleteFont(font);
    }
#endif
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
