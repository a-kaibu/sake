/* dlgspy の出来事の書き方と、独立した一つの組の記録順。 */
#ifndef SAKE_GUEST_DLGSPY_TRACE_H
#define SAKE_GUEST_DLGSPY_TRACE_H

/* 溜めた出来事を書く。 */
static void put_events(void) {
    int i;
    for (i = 0; i < event_count; i++) {
        const EVENT *event = &events[i];
        indent(event->depth);
        switch (event->kind) {
        case SENT:
            put_value("msg", event->msg);
            put_window(" to", event->hwnd);
            put_value(" error", event->error);
            put_args(event->msg, event->wparam, event->lparam);
            break;
        case RETURNED:
            put_value("ret", event->msg);
            put_value(" result", (DWORD)event->lparam);
            put_value(" error", event->error);
            break;
        case PEEKED:
            put_value("peek", event->msg);
            put_window(" to", event->hwnd);
            put_value(" wparam", event->wparam);
            put_value(" lparam", (DWORD)event->lparam);
            break;
        case HANDLED:
            put_value("isdialog", (DWORD)event->lparam);
            put_value(" error", event->error);
            break;
        }
        put("\r\n");
    }
    event_count = 0;
}

/*
 * default.click の末尾の二つの独立した出来事。WM_PAINT と遅れて来る WM_MOUSEMOVE の
 * 順は、どちらが先に列へ届くかで変わる。この一組だけ、両方の全ての出来事が揃っている
 * ときに順をそろえる。引数・返り値・最後のエラーは書き換えない。
 */
typedef struct {
    KIND kind;
    int depth;
    UINT msg;
    BOOL to_window;
} TRACE_SHAPE;

static BOOL same_shape(const EVENT *event, const TRACE_SHAPE *shape, int count) {
    int i;
    for (i = 0; i < count; i++) {
        if (event[i].kind != shape[i].kind || event[i].depth != shape[i].depth || event[i].msg != shape[i].msg ||
            event[i].hwnd != (shape[i].to_window ? window : quit)) {
            return FALSE;
        }
    }
    return TRUE;
}

static void default_click_order(void) {
    static const TRACE_SHAPE mouse[] = {
        {SENT, 1, 0x0084u, FALSE},
        {RETURNED, 1, 0x0084u, FALSE},
        {SENT, 1, 0x0020u, FALSE},
        {SENT, 2, 0x0020u, TRUE},
        {RETURNED, 2, 0x0020u, TRUE},
        {RETURNED, 1, 0x0020u, FALSE},
        {PEEKED, 1, 0x0200u, FALSE},
        {SENT, 2, 0x0200u, FALSE},
        {RETURNED, 2, 0x0200u, FALSE},
    };
    static const TRACE_SHAPE paint[] = {
        {PEEKED, 1, 0x000Fu, FALSE},
        {SENT, 2, 0x000Fu, FALSE},
        {SENT, 3, 0x0014u, FALSE},
        {RETURNED, 3, 0x0014u, FALSE},
        {SENT, 3, 0x0135u, TRUE},
        {RETURNED, 2, 0x000Fu, FALSE},
        {HANDLED, 1, 0x000Fu, FALSE},
    };
    enum { MOUSE = sizeof mouse / sizeof mouse[0], PAINT = sizeof paint / sizeof paint[0] };
    EVENT saved[MOUSE];
    EVENT *first;
    EVENT *previous;
    int i;
    if (event_count < MOUSE + PAINT + 1) {
        return;
    }
    first = events + event_count - MOUSE - PAINT;
    previous = first - 1;
    if (previous->kind != HANDLED || previous->depth != 1 || previous->msg != 0x000Fu || previous->hwnd != ok ||
        !same_shape(first, mouse, MOUSE) || !same_shape(first + MOUSE, paint, PAINT)) {
        return;
    }
    for (i = 0; i < MOUSE; i++) {
        saved[i] = first[i];
    }
    for (i = 0; i < PAINT; i++) {
        first[i] = first[MOUSE + i];
    }
    for (i = 0; i < MOUSE; i++) {
        first[PAINT + i] = saved[i];
    }
}

#endif
