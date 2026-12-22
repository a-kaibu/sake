/*
 * DirectShow の宣言 (strmif.h・control.h の並び)。SDK のヘッダには依存しない。
 */
#ifndef SAKE_GUEST_DSGRAPH_H
#define SAKE_GUEST_DSGRAPH_H
#include "out.h"
#include "ddraw.h"

typedef unsigned short WCH;
typedef struct {
    DWORD low;
    LONG high;
} TIME64;

/* 56a868xx-0ad4-11ce-b03a-0020af0ba770 の形。 */
#define STREAM_IID(first) {first, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* e436ebxx-524f-11ce-9f53-0020af0ba770 の形。 */
#define STREAM_ID(first) {first, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* 32 ビットの符号で決まる媒体の型。 */
#define MEDIA_ID(first) {first, 0x0000, 0x0010, {0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71}}

typedef struct {
    GUID major, sub;
    BOOL fixed, temporal;
    DWORD size;
    GUID format;
    void *unknown;
    DWORD length;
    BYTE *data;
} MEDIA;

typedef HRESULT(WINAPI *F1)(void *);
typedef HRESULT(WINAPI *F2)(void *, const void *);
typedef HRESULT(WINAPI *F3)(void *, const void *, const void *);
typedef HRESULT(WINAPI *F4)(void *, const void *, const void *, const void *);
typedef HRESULT(WINAPI *F5)(void *, const void *, const void *, const void *, const void *);
typedef HRESULT(WINAPI *F6)(void *, const void *, const void *, const void *, const void *, const void *);
#define SLOT(object, at) ((*(void ***)(object))[at])
#define S_OK 0
#define E_NOINTERFACE ((HRESULT)0x80004002u)
#define E_NOTIMPL ((HRESULT)0x80004001u)
#endif
