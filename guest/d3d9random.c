/*
 * Direct3D 9 の物の寿命と装置の口と状態のブロックへ、乱数の呼び出しの列を当てる。
 *
 * テクスチャ・頂点バッファ・インデックスのバッファを作り、据え、見せた参照を手放し、口から取り直し、状態のブロックに覚えさせて戻す。
 * 口やブロックだけが持つ物と、記録の途中の呼び出しが混ざる。一回ごとに、答えと、全ての口と、持っている物の参照の数を書く。
 * 列は決まった種から作るので、どこで動かしても同じ。
 */
#define OUT_HELD 4096
#include "d3d9target.h"

enum { TEXTURES, VERTICES, INDICES, KINDS };
/* 種類ごとの物の数・状態のブロックの数・据える段と流れの数・呼び出しの数。 */
enum { EACH = 3, BLOCKS = 3, PLACES = 3, STEPS = 600 };

/* 一手。`place` は据える口、`empty` は NULL を据えるか、`made` は状態のブロックの種類。 */
typedef struct {
    DWORD act, kind, at, place, empty, verb, block, made;
} OP;

#include "sequence.h"

/* 物と、このゲストが持つ参照の数。数が 0 でも、口かブロックが持てば物は残る。 */
typedef struct {
    void *object;
    DWORD held;
} HELD;

static HELD things[KINDS][EACH];
static void *blocks[BLOCKS];
static int recording;

static DWORD release(void *object) {
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

/* 口から取った物の番号。空は -、知らない物は ?。取った参照は手放す。 */
static void shown(DWORD kind, void *object) {
    DWORD at;
    char name[2] = "?";
    if (object == NULL) {
        put("-");
        return;
    }
    for (at = 0; at < EACH; at++) {
        if (things[kind][at].object == object) {
            name[0] = (char)('0' + at);
        }
    }
    put(name);
    release(object);
}

static void *bound(DWORD kind, DWORD at) {
    void *object = NULL;
    DWORD offset = 0, stride = 0;
    if (kind == TEXTURES) {
        SLOT(CALL2, dev, DEVICE9_GET_TEXTURE)(dev, at, (DWORD)&object);
    } else if (kind == VERTICES) {
        SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, at, (DWORD)&object, (DWORD)&offset, (DWORD)&stride);
    } else {
        SLOT(CALL1, dev, DEVICE9_GET_INDICES)(dev, (DWORD)&object);
    }
    return object;
}

/* 口の数。インデックスのバッファの口は一つ。 */
static DWORD places(DWORD kind) {
    return kind == INDICES ? 1 : PLACES;
}

static void all(void) {
    DWORD kind, at;
    for (kind = 0; kind < KINDS; kind++) {
        put(" ");
        for (at = 0; at < places(kind); at++) {
            shown(kind, bound(kind, at));
        }
    }
    put(" counts");
    for (kind = 0; kind < KINDS; kind++) {
        put(" ");
        for (at = 0; at < EACH; at++) {
            char digit[2] = "-";
            if (things[kind][at].held != 0) {
                digit[0] = (char)('0' + count_of(things[kind][at].object));
            }
            put(digit);
        }
    }
    put(" device ");
    put_hex(count_of(dev));
    put("\r\n");
}

static void answer(const char *name, DWORD at, DWORD value) {
    put(name);
    put(" ");
    put_hex(at);
    put("=");
    put_hex(value);
}

/* 新しい物。前の物が消えた番地に作られても取り違えないように、同じ番地の古い名前を消す。 */
static void make(DWORD kind, DWORD to) {
    void *made = NULL;
    DWORD hr, at;
    if (kind == TEXTURES) {
        hr = SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 4, 4, 1, 0, D3DFMT_X8R8G8B8, MANAGED, (DWORD)&made, 0);
    } else if (kind == VERTICES) {
        hr = SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 64, 8, CORNER_FVF, DEFAULT, (DWORD)&made, 0);
    } else {
        hr = SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 64, 8, 101, DEFAULT, (DWORD)&made, 0);
    }
    for (at = 0; at < EACH; at++) {
        if (things[kind][at].object == made) {
            things[kind][at].object = NULL;
        }
    }
    things[kind][to].object = made;
    things[kind][to].held = made != NULL;
    answer("make", kind * 16 + to, hr);
}

static void set(const OP *op) {
    DWORD kind = op->kind, at = op->place, hr;
    /* 持っていない物は消えたかもしれないので据えない。 */
    const HELD *thing = &things[kind][op->at];
    void *object = op->empty || thing->held == 0 ? NULL : thing->object;
    if (kind == TEXTURES) {
        hr = SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, at, (DWORD)object);
    } else if (kind == VERTICES) {
        hr = SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, at, (DWORD)object, 0, 28);
    } else {
        hr = SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)object);
    }
    answer("set", kind * 16 + at, hr);
}

/* 口から取った参照を、知っている物なら持ち続ける。 */
static void take(DWORD kind, DWORD at) {
    DWORD to;
    void *object = bound(kind, at);
    answer("take", kind * 16 + at, object != NULL);
    for (to = 0; object != NULL && to < EACH; to++) {
        if (things[kind][to].object == object) {
            things[kind][to].held++;
            return;
        }
    }
    if (object != NULL) {
        release(object);
    }
}

static void block_step(DWORD act, DWORD at, DWORD made) {
    void **block = &blocks[at];
    if (*block == NULL) {
        answer("block.create", at, SLOT(CALL2, dev, DEVICE9_CREATE_STATE_BLOCK)(dev, made, (DWORD)block));
    } else if (act == 0) {
        answer("block.release", at, release(*block));
        *block = NULL;
    } else if (act == 1) {
        answer("block.capture", at, SLOT(CALL0, *block, STATEBLOCK9_CAPTURE)(*block));
    } else {
        answer("block.apply", at, SLOT(CALL0, *block, STATEBLOCK9_APPLY)(*block));
    }
}

static void record(DWORD at) {
    if (!recording) {
        recording = 1;
        answer("begin", 0, SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
        return;
    }
    recording = 0;
    if (blocks[at] != NULL) {
        release(blocks[at]);
        blocks[at] = NULL;
    }
    answer("end", at, SLOT(CALL1, dev, DEVICE9_END_STATE_BLOCK)(dev, (DWORD)&blocks[at]));
}

static void plan(OP *op) {
    op->act = roll(16);
    op->kind = roll(KINDS);
    op->at = roll(EACH);
    op->place = roll(places(op->kind));
    op->empty = roll(4) == 0;
    op->verb = roll(4);
    op->block = roll(BLOCKS);
    op->made = 1 + roll(3);
}

static void run(const OP *op) {
    HELD *thing = &things[op->kind][op->at];
    if (op->act < 6) {
        set(op);
    } else if (op->act < 9) {
        if (thing->held == 0) {
            make(op->kind, op->at);
        } else {
            thing->held--;
            answer("release", op->kind * 16 + op->at, release(thing->object));
        }
    } else if (op->act < 11) {
        take(op->kind, op->place);
    } else if (op->act < 15) {
        block_step(op->verb, op->block, op->made);
    } else {
        record(op->block);
    }
}

static void fresh(void) {
}

static void drop(void) {
    DWORD i, kind;
    if (recording) {
        record(0);
        all();
    }
    /* 口が最後に持つ物も消えるように、口を空にしてからブロックと物を手放す。 */
    for (i = 0; i < PLACES; i++) {
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, i, 0);
        SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, i, 0, 0, 0);
    }
    SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, 0);
    for (i = 0; i < BLOCKS; i++) {
        if (blocks[i] != NULL) {
            d3d_release("block.release", blocks[i]);
            blocks[i] = NULL;
        }
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < EACH; i++) {
            for (; things[kind][i].held != 0; things[kind][i].held--) {
                d3d_release("last.release", things[kind][i].object);
            }
            things[kind][i].object = NULL;
        }
    }
}

void entry(void) {
    begin("d3d9random");
    open_device(16, 16);
    play(1);
    close_device();
    finish("d3d9random");
}
