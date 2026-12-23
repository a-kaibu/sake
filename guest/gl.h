/* OpenGL のゲストが使う gdi32 の画素の形式と opengl32 の wgl の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_GL_H
#define SAKE_GUEST_GL_H

#include "paint.h"

typedef void *HGLRC;

typedef struct {
    WORD size;
    WORD version;
    DWORD flags;
    BYTE pixel_type;
    BYTE color_bits;
    BYTE red_bits;
    BYTE red_shift;
    BYTE green_bits;
    BYTE green_shift;
    BYTE blue_bits;
    BYTE blue_shift;
    BYTE alpha_bits;
    BYTE alpha_shift;
    BYTE accum_bits;
    BYTE accum_red_bits;
    BYTE accum_green_bits;
    BYTE accum_blue_bits;
    BYTE accum_alpha_bits;
    BYTE depth_bits;
    BYTE stencil_bits;
    BYTE aux_buffers;
    BYTE layer_type;
    BYTE reserved;
    DWORD layer_mask;
    DWORD visible_mask;
    DWORD damage_mask;
} PIXELFORMATDESCRIPTOR;

_Static_assert(sizeof(PIXELFORMATDESCRIPTOR) == 40, "PIXELFORMATDESCRIPTOR は 40 バイト");

#define PFD_DOUBLEBUFFER 0x00000001u
#define PFD_DRAW_TO_WINDOW 0x00000004u
#define PFD_DRAW_TO_BITMAP 0x00000008u
#define PFD_SUPPORT_GDI 0x00000010u
#define PFD_SUPPORT_OPENGL 0x00000020u
#define PFD_TYPE_RGBA 0
#define PFD_TYPE_COLORINDEX 1

IMPORT int WINAPI ChoosePixelFormat(HDC dc, const PIXELFORMATDESCRIPTOR *want);
IMPORT int WINAPI DescribePixelFormat(HDC dc, int format, UINT size, PIXELFORMATDESCRIPTOR *out);
IMPORT int WINAPI GetPixelFormat(HDC dc);
IMPORT BOOL WINAPI SetPixelFormat(HDC dc, int format, const PIXELFORMATDESCRIPTOR *want);
IMPORT BOOL WINAPI SwapBuffers(HDC dc);

#endif
