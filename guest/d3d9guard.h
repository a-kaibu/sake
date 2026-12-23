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
    DWORD given[4];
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
    default:
        trying.answer = SLOT(CALL4, trying.object, trying.slot)(trying.object, a[0], a[1], a[2], a[3]);
        break;
    }
}

/* 方法の答え。例外なら `raised=` と番号。 */
static inline void try_line(const char *name, void *object, DWORD slot, DWORD count, DWORD a, DWORD b, DWORD c, DWORD d) {
    trying.object = object;
    trying.slot = slot;
    trying.count = count;
    trying.given[0] = a;
    trying.given[1] = b;
    trying.given[2] = c;
    trying.given[3] = d;
    put(name);
    if (escapes(try_now)) {
        line(".raised", raised);
    } else {
        line("", trying.answer);
    }
}

#endif
