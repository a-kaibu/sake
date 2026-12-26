/* 同じロックを二つの口で持ち、片方を離すたびに別の矩形のロックと全体の写しを試す。 */
#define OUT_HELD 1024
#include "wic.h"

typedef enum { DROP, SHARE, READ_ONLY, WRITE_ONLY, BOTH } ACTION;
typedef struct {
    DWORD slot;
    ACTION action;
    DWORD column;
} OP;

#define STEPS 10
#include "sequence.h"

static void *wic, *bitmap, *locks[2];

static void plan(OP *op) {
    static const ACTION actions[] = {DROP, SHARE, READ_ONLY, WRITE_ONLY, BOTH, READ_ONLY};
    op->slot = roll(2);
    op->action = actions[roll(6)];
    op->column = roll(2);
}

static void fresh(void) {
    unsigned char pixels[] = {1, 2, 3, 4};
    bitmap = NULL;
    line("new", CALL7(wic, NEW_BITMAP_MEMORY, 2, 2, &formats[F_GRAY8].guid, 2, sizeof pixels, pixels, &bitmap));
    if (!bitmap) {
        put_held();
        ExitProcess(1);
    }
}

static void release_slot(DWORD slot) {
    if (locks[slot]) {
        put(" release=");
        put_hex(RELEASE(locks[slot]));
        locks[slot] = NULL;
    }
}

static void drop(void) {
    release_slot(0);
    release_slot(1);
    line(" bitmap", RELEASE(bitmap));
}

static void run(const OP *op) {
    DWORD slot = op->slot;
    void *other = locks[1 - slot];
    put(slot ? "B" : "A");
    release_slot(slot);
    if (op->action == DROP) {
        put(" drop");
    } else if (op->action == SHARE) {
        put(" share");
        if (other) {
            put("=");
            put_hex(ADDREF(other));
            locks[slot] = other;
        }
    } else {
        WICRECT rect = {(int)op->column, 0, 1, 2};
        DWORD flags = op->action == READ_ONLY ? 1 : op->action == WRITE_ONLY ? 2 : 3;
        void *got = FILL;
        HRESULT hr = CALL3(bitmap, LOCK, &rect, flags, &got);
        put(op->column ? " right" : " left");
        put(flags == 1 ? " R=" : flags == 2 ? " W=" : " RW=");
        put_hex(hr);
        put("/");
        put_hex(placed(got));
        if (hr == 0 && placed(got) == 1) {
            locks[slot] = got;
        }
    }
}

static void all(void) {
    unsigned char pixels[4];
    fill(pixels, 0xcc, sizeof pixels);
    put(" refs=");
    put_hex(references(bitmap));
    for (DWORD i = 0; i < 2; i++) {
        void *lock = locks[i];
        put(i ? " B=" : " A=");
        if (!lock) {
            put("-");
            continue;
        }
        DWORD w = FILLED, h = FILLED, stride = FILLED, size = FILLED;
        unsigned char *data = NULL;
        put_hex(references(lock));
        put("/");
        put_hex(CALL2(lock, LOCK_SIZE, &w, &h));
        put(":");
        put_hex(w);
        put(",");
        put_hex(h);
        put("/");
        put_hex(CALL1(lock, LOCK_STRIDE, &stride));
        put(":");
        put_hex(stride);
        put("/");
        put_hex(CALL2(lock, LOCK_DATA, &size, &data));
        put(":");
        put_hex(size);
        put(",");
        put_hex(placed(data));
    }
    put(" copy=");
    put_hex(CALL4(bitmap, COPY_PIXELS, NULL, 2, sizeof pixels, pixels));
    bytes(" pixels", pixels, sizeof pixels);
}

void entry(void) {
    begin("wiclockrefs");
    wic = factory();
    if (!wic) {
        ExitProcess(1);
    }
    play(6);
    RELEASE(wic);
    CoUninitialize();
    finish("wiclockrefs");
}
