/*
 * DirectDraw の四つの版を開いて参照の数を書く、ddrefs.c と ddshare.c の共通の部品。
 */
#ifndef SAKE_GUEST_DDROOTS_H
#define SAKE_GUEST_DDROOTS_H

#include "ddface.h"

IMPORT HRESULT WINAPI DirectDrawCreate(GUID *driver, void **dd, void *outer);

#define ROOT_COUNT 4

/* DirectDraw を作る関数。 */
enum maker { EX, OLD };

static const struct known D3DS[] = {
    {"d3d1", {0x3bba0080u, 0x2421, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"d3d2", {0x6aae1ec1u, 0x662a, 0x11d0, {0x88, 0x9d, 0x00, 0xaa, 0x00, 0xbb, 0xb7, 0x6a}}},
    {"d3d3", {0xbb223240u, 0xe72b, 0x11d0, {0xa9, 0xb4, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e}}},
    {"d3d7", {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
};

static void *dd[ROOT_COUNT];

/* 四つの版を開く。`OLD` は DirectDrawCreate、`EX` は DirectDrawCreateEx で作る。 */
static void open_all(enum maker maker) {
    DWORD root;
    void *one = NULL;
    if (maker == EX) {
        DirectDrawCreateEx(NULL, &one, &ROOTS[0].iid, NULL);
    } else {
        DirectDrawCreate(NULL, &one, NULL);
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        ((CALL3)SLOT(one, 0))(one, &ROOTS[root].iid, &dd[root]);
    }
    release(one);
    for (root = 0; root < ROOT_COUNT; root++) {
        ((LEVEL)SLOT(dd[root], 20))(dd[root], NULL, 8);
    }
}

static void counts(const char *name) {
    DWORD root;
    put(" ");
    put(name);
    put("=");
    for (root = 0; root < ROOT_COUNT; root++) {
        char digit[2] = {0, 0};
        digit[0] = (char)('0' + refs(dd[root]));
        put(digit);
    }
}

static inline void close_all(void) {
    DWORD root;
    for (root = 0; root < ROOT_COUNT; root++) {
        word("end", release(dd[root]));
    }
    put("\r\n");
}

/* IDirect3D の版の問い合わせと、そこから DirectDraw へ戻る問い合わせ。 */
static inline void d3d_row(enum maker maker, DWORD root, DWORD version) {
    void *made = (void *)0x5a5a5a5a;
    void *again;
    DWORD to;
    HRESULT hr;
    open_all(maker);
    put(ROOTS[root].name);
    put(" ");
    put(D3DS[version].name);
    hr = ((CALL3)SLOT(dd[root], 0))(dd[root], &D3DS[version].iid, &made);
    word("hr", (DWORD)hr);
    counts("made");
    if (hr != 0) {
        word("out", (DWORD)made);
        close_all();
        return;
    }
    word("refs", refs(made));
    again = NULL;
    word("again", (DWORD)((CALL3)SLOT(dd[root], 0))(dd[root], &D3DS[version].iid, &again));
    word("same", again == made);
    word("refs", refs(made));
    release(again);
    put("\r\n");
    for (to = 0; to < ROOT_COUNT; to++) {
        void *back = NULL;
        hr = ((CALL3)SLOT(made, 0))(made, &ROOTS[to].iid, &back);
        put("  back ");
        put(ROOTS[to].name);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("same", back == dd[to]);
            counts("held");
            word("release", release(back));
        }
        put("\r\n");
    }
    for (to = 0; to < 4; to++) {
        void *other = NULL;
        hr = ((CALL3)SLOT(made, 0))(made, &D3DS[to].iid, &other);
        put("  to ");
        put(D3DS[to].name);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("same", other == made);
            word("refs", refs(other));
            word("from", refs(made));
            counts("held");
            word("release", release(other));
        }
        put("\r\n");
    }
    put("  end");
    word("release", release(made));
    counts("after");
    close_all();
}

#endif
