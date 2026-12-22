/* 一つの呼び出しの答えと最後のエラーを一行で書く。呼び出しの前に最後のエラーを MARK にする。 */
#ifndef SAKE_GUEST_ANSWER_H
#define SAKE_GUEST_ANSWER_H

#include "out.h"

#define MARK 1234u

static inline void answered(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

#define ANSWER(name, call) (SetLastError(MARK), answered((name), (DWORD)(call)))

/* 語の並びを一行で書く。 */
static inline void words(const char *name, const void *data, DWORD count) {
    const DWORD *at = data;
    DWORD i;
    put(name);
    put(":");
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(at[i]);
    }
    put("\r\n");
}

/* 語の並びを、測る前の値で埋める。 */
static inline void untouched(void *data, DWORD count) {
    DWORD *at = data;
    DWORD i;
    for (i = 0; i < count; i++) {
        at[i] = 0xEEEEEEEEu;
    }
}

#endif
