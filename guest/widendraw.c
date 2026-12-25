/*
 * 太いペンで引く図形の絵。
 *
 * 「名前.太さ.端と継ぎ.図形か混ぜ方*=値」。値は 48x48 の絵の画素をまとめた値。
 */
#include "widen.h"

void entry(void) {
    HDC dc;
    LONG w, c, j;
    HGDIOBJ old;
    static const LONG drawn[] = {1, 2, 3, 6, 7, 12};
    static const DWORD modes[] = {13, 7, 6, 1};
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    for (w = 0; w < 6; w++) {
        for (c = 0; c < 3; c++) {
            for (j = 0; j < 4; j++) {
                HGDIOBJ brush = SelectObject(dc, CreateSolidBrush(0x20A050));
                old = SelectObject(dc, geometric((DWORD)(c << 8 | c << 12), (DWORD)drawn[w]));
                SetROP2(dc, (int)modes[j]);
                if (j == 0) {
                    LONG s;
                    for (s = 0; s < 11; s++) {
                        clean(dc);
                        shape(dc, s);
                        picture("shape", drawn[w], c, s);
                    }
                } else {
                    clean(dc);
                    shape(dc, 0);
                    picture("mode.rectangle", drawn[w], c, j);
                    clean(dc);
                    shape(dc, 1);
                    picture("mode.ellipse", drawn[w], c, j);
                    clean(dc);
                    shape(dc, 3);
                    picture("mode.polygon", drawn[w], c, j);
                }
                clean(dc);
                BeginPath(dc);
                special(dc, 18);
                EndPath(dc);
                StrokePath(dc);
                picture("stroke", drawn[w], c, j);
                clean(dc);
                BeginPath(dc);
                special(dc, 18);
                EndPath(dc);
                StrokeAndFillPath(dc);
                picture("both", drawn[w], c, j);
                SetROP2(dc, 13);
                DeleteObject(SelectObject(dc, old));
                DeleteObject(SelectObject(dc, brush));
            }
        }
    }
    ExitProcess(42);
}
