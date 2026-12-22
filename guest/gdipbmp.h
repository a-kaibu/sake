/* GDI+ の絵 (GpBitmap) を作って測るゲストが共に使う宣言。gdiplus.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPBMP_H
#define SAKE_GUEST_GDIPBMP_H

typedef unsigned char PIXEL_BYTE;

typedef struct {
    int width;
    int height;
    int stride;
    DWORD format;
    PIXEL_BYTE *scan0;
    DWORD reserved;
} BITMAPDATA;

IMPORT DWORD WINAPI GdipCreateBitmapFromScan0(int width, int height, int stride, DWORD format, PIXEL_BYTE *scan0, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ bitmap, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ bitmap, int x, int y, DWORD color);
IMPORT DWORD WINAPI GdipBitmapLockBits(GPOBJ bitmap, const int *rect, DWORD flags, DWORD format, BITMAPDATA *data);
IMPORT DWORD WINAPI GdipBitmapUnlockBits(GPOBJ bitmap, BITMAPDATA *data);
IMPORT DWORD WINAPI GdipGetImagePalette(GPOBJ image, void *palette, int size);
IMPORT DWORD WINAPI GdipSetImagePalette(GPOBJ image, const void *palette);

#define FORMATS 14
static const DWORD FORMAT[FORMATS] = {
    0x00030101, 0x00030402, 0x00030803, 0x00101004, 0x00021005, 0x00021006, 0x00061007,
    0x00021808, 0x00022009, 0x0026200a, 0x000e200b, 0x0010300c, 0x0034400d, 0x001c400e,
};
#define PARGB 0x000e200bu
#define ARGB 0x0026200au
#define RGB32 0x00022009u

/* 大きさ `width` × `height`、色の並び `format` の絵。画素は GDI+ が持つ。 */
static inline GPOBJ new_bitmap(int width, int height, DWORD format) {
    GPOBJ made = NULL;
    GdipCreateBitmapFromScan0(width, height, 0, format, NULL, &made);
    return made;
}

static inline void say_bytes(const PIXEL_BYTE *bytes, DWORD count) {
    static const char DIGITS[] = "0123456789abcdef";
    DWORD i;
    char pair[3];
    pair[2] = 0;
    for (i = 0; i < count; i++) {
        pair[0] = DIGITS[bytes[i] >> 4];
        pair[1] = DIGITS[bytes[i] & 15];
        say(pair);
    }
}

#endif
