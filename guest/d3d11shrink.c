/*
 * Direct3D 11 の直ちの文脈の口へ、乱数の呼び出しの列を当てる。
 *
 * 描く先・深さ・描く先と並べる書く口・計算の段の書く口・読む口・頂点と番号のバッファ・流し出す先を、同じテクスチャの重なる番や
 * 重ならない番の見え方と、同じバッファで、でたらめに替える。一回ごとに、替わった全ての口の並びを書く。使っている見え方の参照を
 * 手放して作り直すので、口だけが持つ物も混ざる。列は決まった種から作るので、どこで動かしても同じ。
 */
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

/* 乱数 (線形合同法の上の桁)。 */
static DWORD seed = 20251225;

static DWORD roll(DWORD sides) {
    seed = seed * 1664525 + 1013904223;
    return (seed >> 16) % sides;
}

/* 見え方の作り方: 資源の番号・段・枚の初め・枚の数。種類ごとに同じ番を使うので、同じ番号の見え方は同じ番を見る。 */
static const DWORD PARTS[EACH][4] = {{0, 0, 0, 1}, {0, 0, 1, 1}, {0, 0, 0, 2}, {0, 0, 1, 2}, {0, 1, 0, 1}, {1, 0, 0, 1}, {1, 0, 1, 1}};
static const DWORD MAKERS[KINDS] = {DEVICE3_CREATE_RENDER_TARGET_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW};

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

/* でたらめな見え方か NULL。描く先と深さは寸法が合わなければ黙って捨てられるので、`near` なら初めの二つから選ぶ。 */




typedef struct {
    DWORD act, many, sets, depth, first, count, targets[4], list[4];
} OP;

static OP ops[STEPS];
static unsigned char kept[STEPS];

/* 0 は NULL、ほかは 種類 * 8 + 番 + 1。 */
static DWORD draw(DWORD kind, DWORD near) {
    if (roll(5) == 0) {
        return 0;
    }
    return kind * 8 + roll(near ? 2 : EACH - (kind == DEPTH ? 2 : 0)) + 1;
}

static DWORD draw_buffer(void) {
    return roll(4) == 0 ? 0 : roll(3) + 1;
}

static void plan(OP *op) {
    DWORD near = roll(4) != 0, i, act = roll(16);
    op->act = act;
    if (act < 3) {
        op->many = roll(4);
        for (i = 0; i < op->many; i++) { op->targets[i] = draw(TARGET, near); }
        op->depth = roll(2) == 0 ? 0 : draw(DEPTH, near);
    } else if (act < 7) {
        op->sets = roll(3);
        op->many = roll(3);
        for (i = 0; i < op->many; i++) { op->targets[i] = draw(TARGET, near); }
        op->depth = roll(2) == 0 ? 0 : draw(DEPTH, near);
        op->first = roll(4);
        op->count = roll(3);
        for (i = 0; i < op->count; i++) { op->list[i] = draw(UNORDERED, 0); }
    } else if (act < 9) {
        op->first = roll(3);
        op->count = roll(2) + 1;
        for (i = 0; i < op->count; i++) { op->list[i] = draw(UNORDERED, 0); }
    } else if (act < 12) {
        op->sets = roll(2);
        op->first = roll(2);
        op->count = roll(2) + 1;
        for (i = 0; i < op->count; i++) { op->list[i] = draw(SHADER, 0); }
    } else if (act < 13) {
        op->first = roll(2);
        op->list[0] = draw_buffer();
        op->list[1] = draw_buffer();
    } else if (act < 14) {
        op->many = roll(4);
        for (i = 0; i < op->many; i++) { op->list[i] = draw_buffer(); }
    } else if (roll(8) == 0) {
        op->act = 14;
    } else {
        op->act = 15;
        op->first = roll(KINDS);
        op->many = roll(op->first == DEPTH ? 5 : EACH);
    }
}

static void *seen(DWORD code) {
    return code == 0 ? NULL : views[(code - 1) / 8][(code - 1) % 8];
}

static void spell(const DWORD *list, DWORD many) {
    DWORD i;
    char name[2] = "-";
    for (i = 0; i < many; i++) {
        name[0] = list[i] == 0 ? '-' : (char)(LETTERS[(list[i] - 1) / 8] + (list[i] - 1) % 8);
        put(name);
    }
}

static void tell(const OP *op) {
    char digit[2] = "0";
    digit[0] = (char)('0' + op->first);
    if (op->act < 3) {
        put(" T"); spell(op->targets, op->many); put("/"); spell(&op->depth, 1);
    } else if (op->act < 7) {
        put(op->sets == 0 ? " U" : op->sets == 1 ? " V" : " B");
        if (op->sets != 0) { spell(op->targets, op->many); put("/"); spell(&op->depth, 1); put("/"); }
        put(digit);
        if (op->sets != 1) { spell(op->list, op->count); }
    } else if (op->act < 9) {
        put(" C"); put(digit); spell(op->list, op->count);
    } else if (op->act < 12) {
        put(op->sets ? " P" : " R"); put(digit); spell(op->list, op->count);
    } else if (op->act < 13) {
        put(" vertex");
    } else if (op->act < 14) {
        put(" stream");
    } else if (op->act == 14) {
        put(" X");
    } else {
        DWORD code = op->first * 8 + op->many + 1;
        put(" N"); spell(&code, 1);
    }
}

static void run(const OP *op) {
    void *targets[4], *list[4];
    DWORD strides[2] = {16, 32}, offsets[4] = {0, 0, 0, 0}, i;
    for (i = 0; i < 4; i++) {
        targets[i] = seen(op->targets[i]);
        list[i] = op->act >= 12 ? (op->list[i] == 0 ? NULL : buffers[op->list[i] - 1]) : seen(op->list[i]);
    }
    if (op->act < 3) {
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, op->many, targets, seen(op->depth));
    } else if (op->act < 7) {
        CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, op->sets == 0 ? KEEP : op->many, targets, op->sets == 0 ? NULL : seen(op->depth), op->first, op->sets == 1 ? KEEP : op->count, op->sets == 1 ? NULL : list, NULL);
    } else if (op->act < 9) {
        CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, op->first, op->count, list, NULL);
    } else if (op->act < 12) {
        CTX(SLOTS_CALL, op->sets ? CONTEXT2_PS_SET_SHADER_RESOURCES : CONTEXT2_CS_SET_SHADER_RESOURCES)(context, op->first, op->count, list);
    } else if (op->act < 13) {
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, op->first, 1, list, strides + op->first, offsets);
        CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, list[1], 57, 4);
    } else if (op->act < 14) {
        CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, op->many, list, offsets);
    } else if (op->act == 14) {
        CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    } else {
        SLOT(COUNT, views[op->first][op->many], RELEASE)(views[op->first][op->many]);
        before[op->first][op->many] = views[op->first][op->many];
        views[op->first][op->many] = make_view(op->first, op->many);
    }
}

/* 見え方が指す番の印: 資源 2 つ × 段 2 × 枚 3。見え方の記述から読む。 */
static DWORD covers(void *view, DWORD kind) {
    DWORD desc[6] = {0, 0, 0, 0, 0, 0}, at, bits = 0, res;
    void *owner = NULL;
    SLOT(void(WINAPI *)(void *, void *), view, 8)(view, desc);
    SLOT(void(WINAPI *)(void *, void **), view, 7)(view, &owner);
    res = owner == textures[0] ? 0 : 1;
    SLOT(COUNT, owner, RELEASE)(owner);
    (void)kind;
    for (at = desc[3]; at < desc[3] + desc[4]; at++) {
        bits |= 1u << (res * 6 + desc[2] * 3 + at);
    }
    SLOT(COUNT, view, RELEASE)(view);
    return bits;
}

/* 書く側の口に、同じ番を見る見え方が二つ付いているか。 */
static DWORD clashes(void) {
    void *targets[4], *depth, *list[8];
    DWORD i, all_bits = 0, found = 0, bits;
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 4, targets, &depth);
    if (depth != NULL) { SLOT(COUNT, depth, RELEASE)(depth); }
    for (i = 0; i < 4; i++) {
        if (targets[i] != NULL) { bits = covers(targets[i], TARGET); found |= all_bits & bits; all_bits |= bits; }
    }
    CTX(TARGETS_BOTH_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, NULL, NULL, 0, 6, list);
    for (i = 0; i < 6; i++) {
        if (list[i] != NULL) { bits = covers(list[i], UNORDERED); found |= all_bits & bits; all_bits |= bits; }
    }
    CTX(SLOTS_CALL, CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS)(context, 0, 4, list);
    for (i = 0; i < 4; i++) {
        if (list[i] != NULL) { bits = covers(list[i], UNORDERED); found |= all_bits & bits; all_bits |= bits; }
    }
    return found;
}

static void fresh(void) {
    static const DWORD COLOR[11] = {16, 16, 2, 3, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0};
    static const DWORD DEEP[11] = {16, 16, 2, 3, 45, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    static const DWORD BYTES[6] = {64, USAGE_DEFAULT, BIND_VB | BIND_IB | BIND_SO, 0, 0, 0};
    DWORD i, kind;
    for (i = 0; i < 3; i++) {
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, i == 2 ? DEEP : COLOR, NULL, &textures[i]);
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BYTES, NULL, &buffers[i]);
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < (kind == DEPTH ? 5 : EACH); i++) {
            views[kind][i] = make_view(kind, i);
            before[kind][i] = NULL;
        }
    }
}

static void drop(void) {
    DWORD i, kind;
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < (kind == DEPTH ? 5 : EACH); i++) {
            SLOT(COUNT, views[kind][i], RELEASE)(views[kind][i]);
        }
    }
    for (i = 0; i < 3; i++) {
        SLOT(COUNT, textures[i], RELEASE)(textures[i]);
        SLOT(COUNT, buffers[i], RELEASE)(buffers[i]);
    }
}

/* 残した手だけを、作り立てのテクスチャと見え方へ当てて、最後に重なりが残るか。 */
static DWORD holds(DWORD from, DWORD to, DWORD show) {
    DWORD i, found;
    fresh();
    for (i = from; i < to; i++) {
        if (kept[i]) {
            if (show) { tell(&ops[i]); }
            run(&ops[i]);
            if (show) { put(":"); all(); }
        }
    }
    found = clashes();
    drop();
    return found;
}

static void shrink(DWORD from, DWORD to) {
    DWORD i, size, again = 1;
    put_value("shrink", from);
    put_value("to", to - 1);
    done();
    for (size = (to - from) / 2; size > 1; size /= 2) {
        for (i = from; i + 1 < to; i += size) {
            DWORD end = i + size < to - 1 ? i + size : to - 1, j;
            unsigned char old[STEPS];
            for (j = i; j < end; j++) { old[j] = kept[j]; kept[j] = 0; }
            if (!holds(from, to, 0)) {
                for (j = i; j < end; j++) { kept[j] = old[j]; }
            }
        }
    }
    while (again) {
        again = 0;
        for (i = from; i < to; i++) {
            if (kept[i]) {
                kept[i] = 0;
                if (holds(from, to, 0)) { again = 1; } else { kept[i] = 1; }
            }
        }
    }
    holds(from, to, 1);
}

void entry(void) {
    DWORD i, j, start, found, count = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11shrink: start\r\n");
    open_device();
    for (i = 0; i < STEPS; i++) {
        plan(&ops[i]);
    }
    /* 初めから 40 手ずつ窓をずらし、窓の中で初めて重なりが残る所までを縮める。 */
    for (start = 0; start + 100 <= STEPS && count < 14; start += 20) {
        for (j = 0; j < STEPS; j++) { kept[j] = 1; }
        found = 0;
        fresh();
        for (i = start; i < start + 100; i++) {
            run(&ops[i]);
            if (clashes()) { found = i + 1; break; }
        }
        drop();
        put_value("window", start);
        put_value("found", found);
        done();
        if (found) {
            put_value("again", holds(start, found, 0));
            done();
            shrink(start, found);
            count++;
        }
    }
    put("d3d11shrink: end\r\n");
    ExitProcess(42);
}
