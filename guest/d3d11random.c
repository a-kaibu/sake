/*
 * Direct3D 11 の直ちの文脈の口へ、乱数の呼び出しの列を当てる。
 *
 * 描く先・深さ・描く先と並べる書く口・計算の段の書く口・読む口・頂点と番号のバッファ・流し出す先を、同じテクスチャの重なる番や
 * 重ならない番の見え方と、同じバッファで、でたらめに替える。一回ごとに、替わった全ての口の並びを書く。使っている見え方の参照を
 * 手放して作り直すので、口だけが持つ物も混ざる。列は決まった種から作るので、どこで動かしても同じ。
 */
#define OUT_HELD 4096
#include "d3d11.h"

typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *TARGETS_BOTH)(void *context, DWORD many, void **targets, void *depth, DWORD first, DWORD views, void **unordered, const DWORD *counts);
typedef void(WINAPI *TARGETS_BOTH_TAKE)(void *context, DWORD many, void **targets, void **depth, DWORD first, DWORD views, void **unordered);
typedef void(WINAPI *UAV_CALL)(void *context, DWORD first, DWORD many, void **views, const DWORD *counts);
typedef void(WINAPI *VERTEX_CALL)(void *context, DWORD first, DWORD many, void **buffers, DWORD *strides, DWORD *offsets);
typedef void(WINAPI *INDEX_CALL)(void *context, void *buffer, DWORD format, DWORD offset);
typedef void(WINAPI *INDEX_TAKE)(void *context, void **buffer, DWORD *format, DWORD *offset);
typedef void(WINAPI *STREAM_CALL)(void *context, DWORD many, void **buffers, const DWORD *offsets);
typedef void(WINAPI *STREAM_TAKE)(void *context, DWORD many, void **buffers);
typedef void(WINAPI *PLAIN_CALL)(void *context);

#define CTX(type, slot) SLOT(type, context, slot)
#define KEEP 0xFFFFFFFF

enum { TARGET, UNORDERED, SHADER, DEPTH, KINDS };
/* 種類ごとの見え方の数と、呼び出しの数。 */
enum { EACH = 7, STEPS = 400 };

/* 一手。見え方とバッファの符号は、0 が NULL、ほかは番号に 1 を足した数。 */
typedef struct {
    DWORD act, sets, many, depth, first, count, targets[4], list[4];
} OP;

#include "sequence.h"

/* 見え方の作り方: 資源の番号・段・枚の初め・枚の数。種類ごとに同じ番を使うので、同じ番号の見え方は同じ番を見る。 */
static const DWORD PARTS[EACH][4] = {{0, 0, 0, 1}, {0, 0, 1, 1}, {0, 0, 0, 2}, {0, 0, 1, 2}, {0, 1, 0, 1}, {1, 0, 0, 1}, {1, 0, 1, 1}};
static const DWORD MAKERS[KINDS] = {DEVICE3_CREATE_RENDER_TARGET_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW};

/* 種類ごとの見え方の数。 */
static DWORD many_of(DWORD kind) {
    return kind == DEPTH ? 5 : EACH;
}

static void *textures[3], *views[KINDS][EACH], *before[KINDS][EACH], *buffers[3];

/* 見え方の名前: 種類ごとの初めの字から、番号の順。 */
static const char LETTERS[KINDS] = {'a', 'h', 'o', 'v'};

static void *make_view(DWORD kind, DWORD at) {
    const DWORD *part = PARTS[at];
    void *made = NULL;
    DWORD desc[6] = {28, 5, part[1], part[2], part[3], 0};
    if (kind == SHADER) {
        desc[3] = 1;
        desc[4] = part[2];
        desc[5] = part[3];
    } else if (kind == DEPTH) {
        desc[0] = 45;
        desc[1] = 4;
        desc[2] = 0;
        desc[3] = part[1];
        desc[4] = part[2];
        desc[5] = part[3];
    }
    if (SLOT(MAKE_VIEW, device, MAKERS[kind])(device, textures[kind == DEPTH ? 2 : part[0]], desc, &made) != 0) {
        put("make failed\r\n");
        ExitProcess(1);
    }
    return made;
}

/* 口から取った物の名前を書いて手放す。空は -、作り直す前の見え方は大文字、バッファは数字、知らない物は ?。 */
static void shown(void *object) {
    DWORD kind, at;
    char name[2] = "?";
    if (object == NULL) {
        put("-");
        return;
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (at = 0; at < EACH; at++) {
            if (before[kind][at] == object && name[0] == '?') {
                name[0] = (char)(LETTERS[kind] + at - 'a' + 'A');
            }
        }
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (at = 0; at < EACH && LETTERS[kind] + at <= 'z'; at++) {
            if (views[kind][at] == object) {
                name[0] = (char)(LETTERS[kind] + at);
            }
        }
    }
    for (at = 0; at < 3; at++) {
        if (buffers[at] == object) {
            name[0] = (char)('0' + at);
        }
    }
    put(name);
    SLOT(COUNT, object, RELEASE)(object);
}

static void row(void **objects, DWORD many) {
    DWORD i;
    put(" ");
    for (i = 0; i < many; i++) {
        shown(objects[i]);
    }
}

/* 全ての口。左から、描く先・深さ・並べた書く口・計算の段の書く口・画素と計算の段の読む口・頂点・番号・流し出す先。 */
static void all(void) {
    void *targets[4], *depth, *list[8];
    DWORD strides[2], offsets[2], format, offset;
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 4, targets, &depth);
    row(targets, 4);
    row(&depth, 1);
    CTX(TARGETS_BOTH_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, NULL, NULL, 0, 6, list);
    row(list, 6);
    CTX(SLOTS_CALL, CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS)(context, 0, 4, list);
    row(list, 4);
    CTX(SLOTS_CALL, CONTEXT2_PS_GET_SHADER_RESOURCES)(context, 0, 3, list);
    row(list, 3);
    CTX(SLOTS_CALL, CONTEXT2_CS_GET_SHADER_RESOURCES)(context, 0, 3, list);
    row(list, 3);
    CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 2, list, strides, offsets);
    row(list, 2);
    put(":");
    put_hex(strides[0] * 0x100 + strides[1]);
    CTX(INDEX_TAKE, CONTEXT2_IA_GET_INDEX_BUFFER)(context, list, &format, &offset);
    row(list, 1);
    put(":");
    put_hex(format * 0x100 + offset);
    CTX(STREAM_TAKE, CONTEXT2_SO_GET_TARGETS)(context, 4, list);
    row(list, 4);
    done();
}

/* でたらめな見え方か NULL の符号。描く先と深さは寸法が合わなければ黙って捨てられるので、`near` なら初めの二つから選ぶ。 */
static DWORD pick(DWORD kind, DWORD near) {
    return roll(5) == 0 ? 0 : 1 + roll(near ? 2 : many_of(kind));
}

static DWORD pick_buffer(void) {
    return roll(4) == 0 ? 0 : 1 + roll(3);
}

static void choose(DWORD *list, DWORD many, DWORD kind, DWORD near) {
    DWORD i;
    for (i = 0; i < many; i++) {
        list[i] = pick(kind, near);
    }
}

static void plan(OP *op) {
    DWORD near = roll(4) != 0, i;
    op->act = roll(16);
    if (op->act < 3) {
        op->many = roll(4);
        choose(op->targets, op->many, TARGET, near);
        op->depth = roll(2) == 0 ? 0 : pick(DEPTH, near);
    } else if (op->act < 7) {
        op->sets = roll(3);
        op->many = roll(3);
        choose(op->targets, op->many, TARGET, near);
        op->depth = roll(2) == 0 ? 0 : pick(DEPTH, near);
        op->first = roll(4);
        op->count = roll(3);
        choose(op->list, op->count, UNORDERED, 0);
    } else if (op->act < 9) {
        op->first = roll(3);
        op->count = roll(2) + 1;
        choose(op->list, op->count, UNORDERED, 0);
    } else if (op->act < 12) {
        op->sets = roll(2);
        op->first = roll(2);
        op->count = roll(2) + 1;
        choose(op->list, op->count, SHADER, 0);
    } else if (op->act < 13) {
        op->first = roll(2);
        op->list[0] = pick_buffer();
        op->list[1] = pick_buffer();
    } else if (op->act < 14) {
        op->many = roll(4);
        for (i = 0; i < op->many; i++) {
            op->list[i] = pick_buffer();
        }
    } else if (roll(8) == 0) {
        op->act = 14;
    } else {
        op->act = 15;
        op->sets = roll(KINDS);
        op->first = roll(many_of(op->sets));
    }
}

/* 符号の指す物。 */
static void find(void **from, const DWORD *codes, void **into) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        into[i] = codes[i] == 0 ? NULL : from[codes[i] - 1];
    }
}

static void run(const OP *op) {
    void *targets[4], *list[4], *depth = op->depth == 0 ? NULL : views[DEPTH][op->depth - 1];
    DWORD strides[2] = {16, 32}, offsets[4] = {0, 0, 0, 0};
    find(views[TARGET], op->targets, targets);
    find(op->act < 9 ? views[UNORDERED] : op->act < 12 ? views[SHADER] : buffers, op->list, list);
    if (op->act < 3) {
        put_value("targets", op->many);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, op->many, targets, depth);
    } else if (op->act < 7) {
        DWORD many = op->sets == 0 ? KEEP : op->many, count = op->sets == 1 ? KEEP : op->count;
        put_value("both", many);
        put_value("first", op->first);
        put_value("views", count);
        CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, many, targets, op->sets == 0 ? NULL : depth, op->first, count, op->sets == 1 ? NULL : list, NULL);
    } else if (op->act < 9) {
        put_value("compute", op->first);
        CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, op->first, op->count, list, NULL);
    } else if (op->act < 12) {
        put_value(op->sets ? "pixel" : "read", op->first);
        CTX(SLOTS_CALL, op->sets ? CONTEXT2_PS_SET_SHADER_RESOURCES : CONTEXT2_CS_SET_SHADER_RESOURCES)(context, op->first, op->count, list);
    } else if (op->act < 13) {
        put_value("vertex", op->first);
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, op->first, 1, list, strides + op->first, offsets);
        CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, list[1], 57, 4);
    } else if (op->act < 14) {
        put_value("stream", op->many);
        CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, op->many, list, offsets);
    } else if (op->act < 15) {
        put("clear");
        CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    } else {
        void **view = &views[op->sets][op->first];
        put_value("release", SLOT(COUNT, *view, RELEASE)(*view));
        before[op->sets][op->first] = *view;
        *view = make_view(op->sets, op->first);
    }
}

static void fresh(void) {
    static const DWORD COLOR[11] = {16, 16, 2, 3, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0};
    static const DWORD DEEP[11] = {16, 16, 2, 3, 45, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    static const DWORD BYTES[6] = {64, USAGE_DEFAULT, BIND_VB | BIND_IB | BIND_SO, 0, 0, 0};
    DWORD i, kind;
    for (i = 0; i < 3; i++) {
        put_value("texture", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, i == 2 ? DEEP : COLOR, NULL, &textures[i]));
        put_value("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BYTES, NULL, &buffers[i]));
        done();
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < many_of(kind); i++) {
            views[kind][i] = make_view(kind, i);
            before[kind][i] = NULL;
        }
    }
}

static void drop(void) {
    DWORD i, kind;
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < many_of(kind); i++) {
            put_value("view.release", SLOT(COUNT, views[kind][i], RELEASE)(views[kind][i]));
        }
        done();
    }
    for (i = 0; i < 3; i++) {
        put_value("texture.release", SLOT(COUNT, textures[i], RELEASE)(textures[i]));
        put_value("buffer.release", SLOT(COUNT, buffers[i], RELEASE)(buffers[i]));
        done();
    }
}

void entry(void) {
    begin("d3d11random");
    open_device();
    play(1);
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\n");
    finish("d3d11random");
}
