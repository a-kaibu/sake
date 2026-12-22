/* GDI+ の塗りを測るゲストが共に使う、画素を自分で持つ絵。gdipbmp.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPPAINT_H
#define SAKE_GUEST_GDIPPAINT_H

IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ graphics, int quality);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ graphics, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ graphics, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ graphics, REAL scale);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ graphics, int x, int y);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ graphics, GPOBJ brush, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ graphics, GPOBJ brush, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);

#define PAINTS 12
/* 描く先になる色の並び。 */
static const DWORD PAINT[PAINTS] = {
    0x00030101, 0x00030402, 0x00030803, 0x00021005, 0x00021006, 0x00021808,
    0x00022009, 0x0026200a, 0x000e200b, 0x0010300c, 0x0034400d, 0x001c400e,
};

/* 画素の置き場。GDI+ は番地を 8 で割った余りで計算の組を替えるので、番地を決めておく。`bits_shift` は 4 の倍数。 */
static __declspec(align(16)) PIXEL_BYTE bits_room[8208];
static int bits_shift;
#define bits (bits_room + bits_shift)
static int bits_stride, bits_width, bits_height;
static DWORD bits_format;
static GPOBJ canvas, painter;

/* 画素を疑似乱数 (`mask` で絞る) で埋めた絵と、その描く先。 */
static void open_canvas(DWORD format, int width, int height, DWORD mask) {
    int depth = (int)(format >> 8 & 0xffu), i;
    bits_format = format;
    bits_width = width;
    bits_height = height;
    bits_stride = (width * depth + 31) / 32 * 4;
    for (i = 0; i < bits_stride * height; i++) {
        bits[i] = (PIXEL_BYTE)(next_random() & mask);
    }
    canvas = NULL;
    painter = NULL;
    GdipCreateBitmapFromScan0(width, height, bits_stride, format, bits, &canvas);
    GdipGetImageGraphicsContext(canvas, &painter);
}

static void close_canvas(void) {
    GdipDeleteGraphics(painter);
    GdipDisposeImage(canvas);
}

/* 色 `color` の一色の筆。 */
static inline GPOBJ solid(DWORD color) {
    GPOBJ made = NULL;
    GdipCreateSolidFill(color, &made);
    return made;
}

/* 行ごとの、画素の占めるバイト。`step` 個ごとに、始めの `from` 個を飛ばして書く。 */
static void say_canvas(int from, int step) {
    int depth = (int)(bits_format >> 8 & 0xffu), y, x;
    int bytes = (bits_width * depth + 7) / 8;
    for (y = 0; y < bits_height; y++) {
        say(" ");
        if (step == 1) {
            say_bytes(bits + y * bits_stride, (DWORD)bytes);
        } else {
            for (x = from; x < bytes; x += step) {
                say_bytes(bits + y * bits_stride + x, 1);
            }
        }
    }
    end_line();
}

#endif
