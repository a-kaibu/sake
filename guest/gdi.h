/* gdi のゲストが使う gdi32 と user32 の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_GDI_H
#define SAKE_GUEST_GDI_H

#include "user.h"

typedef void *HDC;
typedef void *HGDIOBJ;
typedef void *HBITMAP;
typedef void *HRGN;
typedef unsigned int COLORREF;
typedef unsigned char BYTE;
typedef unsigned short WORD;

#define RGB(r, g, b) ((COLORREF)((BYTE)(r) | ((WORD)((BYTE)(g)) << 8) | (((DWORD)(BYTE)(b)) << 16)))

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    WORD planes;
    WORD bit_count;
    DWORD compression;
    DWORD size_image;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD clr_used;
    DWORD clr_important;
} BITMAPINFOHEADER;

typedef struct {
    BYTE blue;
    BYTE green;
    BYTE red;
    BYTE reserved;
} RGBQUAD;

typedef struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} BITMAPINFO256;

typedef struct {
    LONG type;
    LONG width;
    LONG height;
    LONG width_bytes;
    WORD planes;
    WORD bits_pixel;
    LPVOID bits;
} BITMAP;

#define BI_RGB 0u
#define DIB_RGB_COLORS 0u
#define CLR_INVALID 0xFFFFFFFFu
#define WHITE_BRUSH 0
#define BLACK_BRUSH 4
#define NULL_BRUSH 5
#define SRCCOPY 0x00CC0020u
#define SRCPAINT 0x00EE0086u
#define SRCAND 0x008800C6u
#define SRCINVERT 0x00660046u
#define NOTSRCCOPY 0x00330008u
#define PATCOPY 0x00F00021u
#define PATINVERT 0x005A0049u
#define DSTINVERT 0x00550009u
#define BLACKNESS 0x00000042u
#define WHITENESS 0x00FF0062u
#define NULLREGION 1
#define SIMPLEREGION 2
#define COMPLEXREGION 3

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HBITMAP WINAPI CreateDIBSection(HDC dc, const void *info, UINT usage, LPVOID *bits, HANDLE section, DWORD offset);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ object);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ object);
IMPORT int WINAPI GetObjectA(HGDIOBJ object, int size, LPVOID out);
IMPORT HBRUSH WINAPI CreateSolidBrush(COLORREF color);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int cx, int cy, DWORD rop);
IMPORT BOOL WINAPI BitBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, DWORD rop);
IMPORT COLORREF WINAPI SetPixel(HDC dc, int x, int y, COLORREF color);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI SetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI IntersectClipRect(HDC dc, int left, int top, int right, int bottom);
IMPORT int WINAPI SelectClipRgn(HDC dc, HRGN region);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT UINT WINAPI SetDIBColorTable(HDC dc, UINT start, UINT count, const RGBQUAD *colors);
IMPORT UINT WINAPI GetDIBColorTable(HDC dc, UINT start, UINT count, RGBQUAD *colors);
IMPORT int WINAPI FillRect(HDC dc, const RECT *rect, HBRUSH brush);

#endif
