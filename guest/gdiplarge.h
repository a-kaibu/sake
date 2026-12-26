/*
 * 64 画素より大きい字の GdipDrawString の画素を、大きさ・書体・字・文字の滑らかさの組で測る。
 */
#include "gdiplus.h"
#include "gdipshow.h"
int _fltused = 0;
static REAL B(float f) { union { float f; REAL r; } u; u.f = f; return u.r; }
/* 倍率の番号の組ごとの em の画素の数。 */
static const float SIZES[2][4] = {{65, 96, 99, 100}, {101, 128, 200, 300}};
void entry(void) {
    DWORD token; GPOBJ fam[2], format; int s, f, hint, c;
    static const U16 *const TEXTS[2] = {u"Ag", u"\u6f22"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = show_start();
    fam[0] = named(u"MS Gothic"); fam[1] = named(u"MS PGothic");
    view(128, 96);
    format = new_format(TRUE, NO_CLIP | NO_WRAP);
    for (s = 0; s < 4; s++) for (f = 0; f < 2; f++) for (c = 0; c < 2; c++) for (hint = 0; hint < HINTS; hint++) {
        float size = SIZES[FIRST_SIZE][s];
        REAL at[4];
        GPOBJ font;
        /* これより大きい灰色と ClearType の字は、Windows が別の描き方にする */
        if ((size > 99 && (hint == 3 || hint == 4)) || (size > 100 && (hint == 0 || hint == 5))) continue;
        font = new_font(fam[f], B(size));
        at[0] = B(2); at[1] = B(2 - size / 4); at[2] = 0; at[3] = 0;
        one("t", (DWORD)size << 8 | f << 4 | c, 0, TEXTS[c], font, at, format, hint);
        GdipDeleteFont(font);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
