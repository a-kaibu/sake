/* GDI+ で文章を描くゲストが共に使う宣言。gdiplus.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPDRAW_H
#define SAKE_GUEST_GDIPDRAW_H

#include "gdiptext.h"

IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ graphics, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);

#define WHITE 0xffffffffu
#define BLACK 0xff000000u
/* 折り返さない。 */
#define NO_WRAP 0x1000u
/* 長方形の外も描く。 */
#define NO_CLIP 0x4000u
/* いつも行に割り付ける (Windows の内部の旗)。 */
#define ALWAYS_LAID 0x40000000u

/* 棒の書体 (stripfont.h) の行の、棒の通る画素の行。 */
#define ROW 11

/* `width` × `height` の白い絵 `pixels` を、白黒の字で描く先。長さの単位は画素。 */
static inline GPOBJ strip_canvas(DWORD *pixels, int width, int height, GPOBJ *image) {
    GPOBJ graphics = NULL;
    int i;
    for (i = 0; i < width * height; i++) {
        pixels[i] = WHITE;
    }
    GdipCreateBitmapFromScan0(width, height, width * 4, ARGB, (PIXEL_BYTE *)pixels, image);
    GdipGetImageGraphicsContext(*image, &graphics);
    GdipSetPageUnit(graphics, PIXELS);
    GdipSetTextRenderingHint(graphics, 1);
    return graphics;
}

#endif
