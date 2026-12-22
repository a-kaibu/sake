/* opengl32 の wgl の宣言。gdi32 の関数だけを呼ぶゲストは、opengl32 を import しないように gl.h だけを読む。 */
#ifndef SAKE_GUEST_WGL_H
#define SAKE_GUEST_WGL_H

#include "gl.h"

typedef struct {
    HDC dc;
    UINT flags;
} WGLSWAP;

IMPORT BOOL WINAPI wglCopyContext(HGLRC from, HGLRC to, UINT mask);
IMPORT HGLRC WINAPI wglCreateContext(HDC dc);
IMPORT HGLRC WINAPI wglCreateLayerContext(HDC dc, int plane);
IMPORT BOOL WINAPI wglDeleteContext(HGLRC context);
IMPORT BOOL WINAPI wglDescribeLayerPlane(HDC dc, int format, int plane, UINT size, LPVOID out);
IMPORT HGLRC WINAPI wglGetCurrentContext(void);
IMPORT HDC WINAPI wglGetCurrentDC(void);
IMPORT int WINAPI wglGetLayerPaletteEntries(HDC dc, int plane, int start, int count, COLORREF *out);
IMPORT BOOL WINAPI wglMakeCurrent(HDC dc, HGLRC context);
IMPORT BOOL WINAPI wglRealizeLayerPalette(HDC dc, int plane, BOOL realize);
IMPORT int WINAPI wglSetLayerPaletteEntries(HDC dc, int plane, int start, int count, const COLORREF *in);
IMPORT BOOL WINAPI wglShareLists(HGLRC from, HGLRC to);
IMPORT BOOL WINAPI wglSwapLayerBuffers(HDC dc, UINT planes);
IMPORT DWORD WINAPI wglSwapMultipleBuffers(UINT count, const WGLSWAP *swaps);
IMPORT int WINAPI wglChoosePixelFormat(HDC dc, const PIXELFORMATDESCRIPTOR *want);
IMPORT int WINAPI wglDescribePixelFormat(HDC dc, int format, UINT size, PIXELFORMATDESCRIPTOR *out);
IMPORT int WINAPI wglGetPixelFormat(HDC dc);
IMPORT BOOL WINAPI wglSetPixelFormat(HDC dc, int format, const PIXELFORMATDESCRIPTOR *want);
IMPORT BOOL WINAPI wglSwapBuffers(HDC dc);

#endif
