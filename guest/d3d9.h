/* Direct3D 9 のゲストが使う宣言。SDK のヘッダには依存しない。方法は仮想関数の表の番号で呼ぶ。 */
#ifndef SAKE_GUEST_D3D9_H
#define SAKE_GUEST_D3D9_H

#include "win.h"
#include "user.h"
#include "ddraw.h"

/* オブジェクト `object` の `slot` 番目の方法を型 `type` で。 */
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

typedef DWORD(WINAPI *CALL0)(void *self);
typedef DWORD(WINAPI *CALL1)(void *self, DWORD a);
typedef DWORD(WINAPI *CALL2)(void *self, DWORD a, DWORD b);
typedef DWORD(WINAPI *CALL3)(void *self, DWORD a, DWORD b, DWORD c);
typedef DWORD(WINAPI *CALL4)(void *self, DWORD a, DWORD b, DWORD c, DWORD d);
typedef DWORD(WINAPI *CALL5)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e);
typedef DWORD(WINAPI *CALL6)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
typedef DWORD(WINAPI *CALL8)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h);

IMPORT void *WINAPI Direct3DCreate9(UINT version);

#define D3DFMT_A8R8G8B8 21u
#define D3DFMT_X8R8G8B8 22u

static inline void d3d_release(const char *name, void *object) {
    line(name, SLOT(CALL0, object, 2)(object));
}

/* 答えの後に `count` 個の語を書く。 */
static inline void d3d_words(const char *name, DWORD hr, const DWORD *words, DWORD count) {
    DWORD i;
    put(name);
    put("=");
    put_hex(hr);
    for (i = 0; i < count; i++) {
        put(i == 0 ? " " : ",");
        put_hex(words[i]);
    }
    put("\r\n");
}

static inline void d3d_fill(DWORD *words, DWORD count, DWORD value) {
    DWORD i;
    for (i = 0; i < count; i++) {
        words[i] = value;
    }
}

#endif
