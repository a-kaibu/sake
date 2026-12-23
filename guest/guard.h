/* 例外を起こすかもしれない呼び出しから抜け出す仕組み (SEH)。登録を手で積む。 */
#ifndef SAKE_GUEST_GUARD_H
#define SAKE_GUEST_GUARD_H

#include "sehseen.h"

/* 例外の番号。登録はスタックの上に無ければ Windows が使わない。 */
static DWORD raised;

static inline int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    raised = record->code;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* `body` を呼ぶ。例外で抜け出したなら 1 で、番号は raised。 */
static inline DWORD escapes(void (*body)(void)) {
    Registration frame;
    raised = 0;
    return attempt(&frame, on_raise, body);
}

#endif
