/* OleLoadPicture で絵を読むゲスト (olepicture.c・olebmp.c) の共通の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_OLEPICTURE_H
#define SAKE_GUEST_OLEPICTURE_H

#include "out.h"
#include "paint.h"
#include "input.h"

typedef struct {
    DWORD data1;
    WORD data2;
    WORD data3;
    BYTE data4[8];
} GUID;

typedef struct Unknown Unknown;
typedef struct {
    LONG(WINAPI *query_interface)(Unknown *self, const GUID *iid, void **out);
    DWORD(WINAPI *add_ref)(Unknown *self);
    DWORD(WINAPI *release)(Unknown *self);
} UnknownVtbl;
struct Unknown {
    const UnknownVtbl *vtbl;
};

typedef struct Picture Picture;
typedef struct {
    LONG(WINAPI *query_interface)(Picture *self, const GUID *iid, void **out);
    DWORD(WINAPI *add_ref)(Picture *self);
    DWORD(WINAPI *release)(Picture *self);
    LONG(WINAPI *get_handle)(Picture *self, DWORD *handle);
    LONG(WINAPI *get_hpal)(Picture *self, DWORD *palette);
    LONG(WINAPI *get_type)(Picture *self, SHORT *type);
    LONG(WINAPI *get_width)(Picture *self, LONG *width);
    LONG(WINAPI *get_height)(Picture *self, LONG *height);
    LONG(WINAPI *render)(Picture *self, HDC dc, LONG x, LONG y, LONG cx, LONG cy, LONG src_x, LONG src_y, LONG src_cx, LONG src_cy, const RECT *bounds);
} PictureVtbl;
struct Picture {
    const PictureVtbl *vtbl;
};

typedef void *HGLOBAL;
typedef void *HRSRC;
IMPORT HRSRC WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HGLOBAL WINAPI LoadResource(HINSTANCE module, HRSRC resource);
IMPORT LPVOID WINAPI LockResource(HGLOBAL data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HRSRC resource);
IMPORT HGLOBAL WINAPI GlobalAlloc(UINT flags, DWORD bytes);
IMPORT LPVOID WINAPI GlobalLock(HGLOBAL memory);
IMPORT BOOL WINAPI GlobalUnlock(HGLOBAL memory);
IMPORT UINT WINAPI GlobalFlags(HGLOBAL memory);
IMPORT int WINAPI MulDiv(int number, int numerator, int denominator);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT LONG WINAPI CoInitialize(void *reserved);
IMPORT LONG WINAPI CreateStreamOnHGlobal(HGLOBAL memory, BOOL release, Unknown **stream);
IMPORT LONG WINAPI OleLoadPicture(Unknown *stream, LONG size, BOOL run_mode, const GUID *iid, void **out);

#define GMEM_MOVEABLE 0x0002u
#define LOGPIXELSX 88
#define LOGPIXELSY 90
#define RT_RCDATA ((LPCSTR)10)

static const GUID IID_IPicture = {0x7BF80980u, 0xBF32u, 0x101Au, {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};

static inline void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static inline void put_byte(BYTE value) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[value >> 4];
    text[1] = digits[value & 15];
    text[2] = 0;
    put(text);
}

#endif
