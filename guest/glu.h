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
IMPORT void *WINAPI gluNewQuadric(void);
IMPORT void WINAPI gluDeleteQuadric(void *quad);
IMPORT void WINAPI gluQuadricDrawStyle(void *quad, DWORD style);
IMPORT void WINAPI gluQuadricNormals(void *quad, DWORD normals);
IMPORT void WINAPI gluQuadricOrientation(void *quad, DWORD orientation);
IMPORT void WINAPI gluQuadricTexture(void *quad, DWORD textured);
IMPORT void WINAPI gluQuadricCallback(void *quad, DWORD which, void (WINAPI *callback)(DWORD));
IMPORT void WINAPI gluSphere(void *quad, double radius, int slices, int stacks);
IMPORT void WINAPI gluCylinder(void *quad, double base, double top, double height, int slices, int stacks);
IMPORT void WINAPI gluDisk(void *quad, double inner, double outer, int slices, int loops);
IMPORT void WINAPI gluPartialDisk(void *quad, double inner, double outer, int slices, int loops, double start, double sweep);

#endif
