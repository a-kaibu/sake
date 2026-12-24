/*
 * DirectDraw と面のインターフェイスの版を扱う検査 (ddfaces.c・ddrefs.c) の共通の部品。
 */
#ifndef SAKE_GUEST_DDFACE_H
#define SAKE_GUEST_DDFACE_H

#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *CALL2)(void *self, void *a);
typedef HRESULT(WINAPI *CALL3)(void *self, const void *a, void *b);
typedef HRESULT(WINAPI *CALL4)(void *self, void *a, void **b, void *c);
typedef HRESULT(WINAPI *LEVEL)(void *self, HWND hwnd, DWORD flags);
#define SLOT(object, at) ((*(void ***)(object))[at])

struct known {
    const char *name;
    GUID iid;
};

static const struct known ROOTS[] = {
    {"dd7", {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}}},
    {"dd4", {0x9c59509au, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}}},
    {"dd2", {0xb3a6f3e0u, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"dd1", {0x6c14db80u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}},
};

static const struct known FACES[] = {
    {"unk", {0x00000000u, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"s1", {0x6c14db81u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}},
    {"s2", {0x57805885u, 0x6eec, 0x11cf, {0x94, 0x41, 0xa8, 0x23, 0x03, 0xc1, 0x0e, 0x27}}},
    {"s3", {0xda044e00u, 0x69b2, 0x11d0, {0xa1, 0xd5, 0x00, 0xaa, 0x00, 0xb8, 0xdf, 0xbb}}},
    {"s4", {0x0b2b8630u, 0xad35, 0x11d0, {0x8e, 0xa6, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}}},
    {"s7", {0x06675a80u, 0x3b9b, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}}},
    {"tex1", {0x2cdcd9e0u, 0x25a0, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"tex2", {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"gamma", {0x69c11c3eu, 0xb46b, 0x11d1, {0xad, 0x7a, 0x00, 0xc0, 0x4f, 0xc2, 0x9b, 0x4e}}},
    {"bogus", {0x0123abcdu, 0x4567, 0x89ab, {0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef}}},
    {"color", {0x4b9f0ee0u, 0x0d7e, 0x11d0, {0x9b, 0x06, 0x00, 0xa0, 0xc9, 0x03, 0xa3, 0xb8}}},
};
#define FACE_COUNT (sizeof FACES / sizeof FACES[0])
#define ALL_FACES 6

static DWORD desc[31];
static void *seen[32];
static DWORD seen_count;

static void clear(DWORD size) {
    DWORD i;
    for (i = 0; i < sizeof desc / sizeof desc[0]; i++) {
        desc[i] = 0;
    }
    desc[0] = size;
}

/* 番地の、見つけた順の番号 (1 から)。NULL は 0。 */
static inline DWORD id(void *object) {
    DWORD i;
    if (object == NULL) {
        return 0;
    }
    for (i = 0; i < seen_count; i++) {
        if (seen[i] == object) {
            return i + 1;
        }
    }
    seen[seen_count] = object;
    seen_count++;
    return seen_count;
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 参照の数 (AddRef して Release した答え)。 */
static DWORD refs(void *object) {
    ((CALL1)SLOT(object, 1))(object);
    return (DWORD)((CALL1)SLOT(object, 2))(object);
}

static DWORD release(void *object) {
    return (DWORD)((CALL1)SLOT(object, 2))(object);
}

static inline HRESULT ask(void *object, DWORD face, void **got) {
    *got = (void *)0x5a5a5a5a;
    return ((CALL3)SLOT(object, 0))(object, &FACES[face].iid, got);
}

#endif
