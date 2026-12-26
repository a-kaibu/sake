/* OpenGL のゲストが使う glu32 の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_GLU_H
#define SAKE_GUEST_GLU_H

#include "glcalls.h"

typedef unsigned short WCHAR;

IMPORT const BYTE *WINAPI gluErrorString(DWORD error);
IMPORT const WCHAR *WINAPI gluErrorUnicodeStringEXT(DWORD error);
IMPORT const BYTE *WINAPI gluGetString(DWORD name);
IMPORT void WINAPI gluLookAt(double ex, double ey, double ez, double cx, double cy, double cz, double ux, double uy, double uz);
IMPORT void WINAPI gluOrtho2D(double left, double right, double bottom, double top);
IMPORT void WINAPI gluPerspective(double fovy, double aspect, double near_at, double far_at);
IMPORT void WINAPI gluPickMatrix(double x, double y, double width, double height, int *viewport);
IMPORT int WINAPI gluProject(double x, double y, double z, const double *model, const double *proj, const int *viewport, double *wx, double *wy, double *wz);
IMPORT int WINAPI gluUnProject(double wx, double wy, double wz, const double *model, const double *proj, const int *viewport, double *x, double *y, double *z);
IMPORT int WINAPI gluScaleImage(DWORD format, int width_in, int height_in, DWORD type_in, const void *data_in, int width_out, int height_out, DWORD type_out, void *data_out);
IMPORT int WINAPI gluBuild1DMipmaps(DWORD target, int components, int width, DWORD format, DWORD type, const void *data);
IMPORT int WINAPI gluBuild2DMipmaps(DWORD target, int components, int width, int height, DWORD format, DWORD type, const void *data);

#endif
