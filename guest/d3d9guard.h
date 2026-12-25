/* Direct3D 9 の方法を、例外を起こしても続けられるように呼ぶ。 */
#ifndef SAKE_GUEST_D3D9GUARD_H
#define SAKE_GUEST_D3D9GUARD_H

#include "d3d9target.h"
#include "guard.h"

/* 呼ぶ方法。引数は `count` 個。 */
static struct {
    void *object;
    DWORD slot;
    DWORD count;
    DWORD given[5];
    DWORD answer;
} trying;

static inline void try_now(void) {
    const DWORD *a = trying.given;
    switch (trying.count) {
    case 1:
        trying.answer = SLOT(CALL1, trying.object, trying.slot)(trying.object, a[0]);
        break;
    case 2:
        trying.answer = SLOT(CALL2, trying.object, trying.slot)(trying.object, a[0], a[1]);
        break;
    case 3:
        trying.answer = SLOT(CALL3, trying.object, trying.slot)(trying.object, a[0], a[1], a[2]);
        break;
    case 4:
        trying.answer = SLOT(CALL4, trying.object, trying.slot)(trying.object, a[0], a[1], a[2], a[3]);
        break;
    default:
        trying.answer = SLOT(CALL5, trying.object, trying.slot)(trying.object, a[0], a[1], a[2], a[3], a[4]);
        break;
    }
}

/* 方法の答え。例外なら `raised=` と番号。 */
static inline void try_call(const char *name, void *object, DWORD slot, DWORD count, const DWORD *given) {
    DWORD i;
    trying.object = object;
    trying.slot = slot;
    trying.count = count;
    for (i = 0; i < count; i++) {
        trying.given[i] = given[i];
    }
    put(name);
    if (escapes(try_now)) {
        line(".raised", raised);
    } else {
        line("", trying.answer);
    }
}

/* 引数が四つまでの方法の [`try_call`]。 */
static inline void try_line(const char *name, void *object, DWORD slot, DWORD count, DWORD a, DWORD b, DWORD c, DWORD d) {
    DWORD given[4];
    given[0] = a;
    given[1] = b;
    given[2] = c;
    given[3] = d;
    try_call(name, object, slot, count, given);
}

#endif
