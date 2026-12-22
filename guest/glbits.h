/* DIB の面に文脈を付けるゲストの共通の部分: 形式を選んで文脈を作り、面のバイトを書き出す。 */
#ifndef SAKE_GUEST_GLBITS_H
#define SAKE_GUEST_GLBITS_H

#include "out.h"
#include "glcanvas.h"
#include "glcalls.h"

#define GL_ACCUM_BUFFER_BIT 0x200u
#define GL_COLOR_BUFFER_BIT 0x4000u
#define GL_DEPTH_BUFFER_BIT 0x100u
#define GL_STENCIL_BUFFER_BIT 0x400u
#define GL_LOAD 0x101u
#define GL_RETURN 0x102u
#define GL_DITHER 0xBD0u
#define GL_SCISSOR_TEST 0xC11u
#define GL_COLOR_INDEX 0x1900u
#define GL_STENCIL_INDEX 0x1901u
#define GL_DEPTH_COMPONENT 0x1902u
#define GL_RGBA 0x1908u
#define GL_UNSIGNED_BYTE 0x1401u
#define GL_FLOAT 0x1406u

int _fltused = 1;

/* DC `dc` に、色のビット数と画素の型とアルファのビット数で選んだ形式を付ける。付けた形式の番号 (付かなければ 0)。 */
static inline int pick(HDC dc, DWORD flags, int color_bits, BYTE pixel_type, int alpha_bits) {
    PIXELFORMATDESCRIPTOR want;
    DWORD i;
    int index;
    for (i = 0; i < sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | flags;
    want.pixel_type = pixel_type;
    want.color_bits = (BYTE)color_bits;
    want.alpha_bits = (BYTE)alpha_bits;
    want.accum_bits = 64;
    want.depth_bits = 32;
    want.stencil_bits = 8;
    index = ChoosePixelFormat(dc, &want);
    return SetPixelFormat(dc, index, &want) ? index : 0;
}

/* バイトの並びを、一行 `pitch` バイトで `rows` 行書き出す。 */
static inline void dump(const char *name, const BYTE *bytes, int pitch, int rows) {
    static const char DIGITS[] = "0123456789ABCDEF";
    char pair[3];
    int x;
    int y;
    pair[2] = 0;
    GdiFlush();
    for (y = 0; y < rows; y++) {
        put(name);
        put(" ");
        for (x = 0; x < pitch; x++) {
            BYTE value = ((const volatile BYTE *)bytes)[y * pitch + x];
            pair[0] = DIGITS[value >> 4];
            pair[1] = DIGITS[value & 15];
            put(pair);
        }
        put("\r\n");
    }
}

/* 所ごとに違うバイトで埋める。 */
static inline void wash(BYTE *bytes, int count) {
    int i;
    for (i = 0; i < count; i++) {
        ((volatile BYTE *)bytes)[i] = (BYTE)(i * 0x1D + 0x35);
    }
}

#endif
