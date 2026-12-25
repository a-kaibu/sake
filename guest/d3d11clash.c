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
static void *pick(DWORD kind, DWORD near) {
    if (roll(5) == 0) {
        return NULL;
    }
    return views[kind][roll(near ? 2 : EACH - (kind == DEPTH ? 2 : 0))];
}

static void *buffer(void) {
    return roll(4) == 0 ? NULL : buffers[roll(3)];
}

static void choose(void **list, DWORD many, DWORD kind, DWORD near) {
    DWORD i;
    for (i = 0; i < many; i++) {
        list[i] = pick(kind, near);
    }
}

static void remake(void) {
    DWORD kind = roll(KINDS), at = roll(kind == DEPTH ? 5 : EACH);
    put_value("release", SLOT(COUNT, views[kind][at], RELEASE)(views[kind][at]));
    before[kind][at] = views[kind][at];
    views[kind][at] = make_view(kind, at);
}

static void step(void) {
    void *targets[4], *list[4], *depth;
    DWORD strides[2] = {16, 32}, offsets[4] = {0, 0, 0, 0}, near = roll(4) != 0, many, first, i, act = roll(16);
    if (act < 3) {
        many = roll(4);
        choose(targets, many, TARGET, near);
        depth = roll(2) == 0 ? NULL : pick(DEPTH, near);
        put_value("targets", many);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, many, targets, depth);
    } else if (act < 7) {
        DWORD sets = roll(3);
        many = roll(3);
        choose(targets, many, TARGET, near);
        depth = roll(2) == 0 ? NULL : pick(DEPTH, near);
        first = roll(4);
        i = roll(3);
        choose(list, i, UNORDERED, 0);
        put_value("both", sets == 0 ? KEEP : many);
        put_value("first", first);
        put_value("views", sets == 1 ? KEEP : i);
        CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, sets == 0 ? KEEP : many, targets, sets == 0 ? NULL : depth, first, sets == 1 ? KEEP : i, sets == 1 ? NULL : list, NULL);
    } else if (act < 9) {
        first = roll(3);
        many = roll(2) + 1;
        choose(list, many, UNORDERED, 0);
        put_value("compute", first);
        CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, first, many, list, NULL);
    } else if (act < 12) {
        DWORD pixel = roll(2);
        first = roll(2);
        many = roll(2) + 1;
        choose(list, many, SHADER, 0);
        put_value(pixel ? "pixel" : "read", first);
        CTX(SLOTS_CALL, pixel ? CONTEXT2_PS_SET_SHADER_RESOURCES : CONTEXT2_CS_SET_SHADER_RESOURCES)(context, first, many, list);
    } else if (act < 13) {
        first = roll(2);
        list[0] = buffer();
        put_value("vertex", first);
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, first, 1, list, strides + first, offsets);
        list[0] = buffer();
        CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, list[0], 57, 4);
    } else if (act < 14) {
        many = roll(4);
        for (i = 0; i < many; i++) {
            list[i] = buffer();
        }
        put_value("stream", many);
        CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, many, list, offsets);
    } else if (roll(8) == 0) {
        put("clear");
        CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    } else {
        remake();
    }
    all();
}


static void *named(char c) {
    DWORD kind;
    if (c == '-') {
        return NULL;
    }
    for (kind = KINDS; kind-- > 0;) {
        if (c >= LETTERS[kind]) {
            return views[kind][c - LETTERS[kind]];
        }
    }
    return NULL;
}

static DWORD gather(void **list, const char **text) {
    DWORD many = 0;
    while (**text != 0 && **text != ' ' && **text != '/') {
        list[many++] = named(*(*text)++);
    }
    return many;
}

/* X=ClearState, T描く先/深さ, U番 書く口 (描く先を残す), B描く先/深さ/番 書く口, C番 計算の書く口, P番 画素の読む口, N見え方を作り直す */
static void play(const char *text) {
    void *targets[8], *list[8], *depth = NULL;
    DWORD offsets, many, count, first;
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    (void)offsets;
    put(text);
    put(":");
    while (*text != 0) {
        char act = *text++;
        if (act == ' ') {
            continue;
        }
        if (act == 'X') {
            CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
            continue;
        }
        if (act == 'T' || act == 'B') {
            many = gather(targets, &text);
            text++;
            depth = named(*text++);
            if (act == 'T') {
                CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, many, targets, depth);
                continue;
            }
            text++;
        } else {
            many = KEEP;
        }
        first = (DWORD)(*text++ - '0');
        count = gather(list, &text);
        if (act == 'B' || act == 'U') {
            CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, many, targets, depth, first, count, list, NULL);
        } else if (act == 'C') {
            CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, first, count, list, NULL);
        } else {
            CTX(SLOTS_CALL, act == 'P' ? CONTEXT2_PS_SET_SHADER_RESOURCES : CONTEXT2_CS_SET_SHADER_RESOURCES)(context, first, count, list);
        }
    }
    all();
}

static const char *const SCENES[] = {
    "Taa/-", "Tbb/-", "Taba/-", "Taab/-", "Tbaa/-", "Taa/v", "Tcc/-", "Tcd/-", "Tee/-", "Tff/-", "Tab/-", "Tac/-",
    "C0hh", "C0ii", "C0ll", "C0mm", "C0hj", "C0hi", "C0jk", "U0hh", "U0hj", "U0hi", "C0lh", "C0hl", "C0hm",
    "C0kh P0p", "C0kh P0o", "C0kh P0r", "C0hk P0p", "C0hk P0o", "C0hi P0p", "C0hi P0o", "C0hl P0o", "C0hl P0s", "C0lh P0o", "C0lh P0s", "C0hm P0o", "C0hm P0t",
    "C0h P0o", "C0i P0p", "C0i P0o", "C0j P0o", "C0k P0r", "C0k P0p", "C0h C1i P0o", "C0h C1i P0p", "C0h C2l P0o", "C0hi C1- P0o", "C0hi C0- P0p", "C0kh C0k P0r",
    "Tab/- P0o", "Tab/- P0p", "Ta-a/- P0-o", "Tba/- P0o", "Tba/- P0p", "Ta/- P0o", "Tb/- P0p", "Tc/- P0o", "Tae/- P0o",
    "C0h Ta/-", "C0hi Ta/-", "C0hi Tb/-", "C0hl Ta/-", "C0kh Ta/-", "C0kh Tb/-", "C0h Tab/-", "C0h Tba/-", "C0h T-a/-", "C0kh Tab/-", "C0hi Tab/-", "C0hi Tba/-",
    "C0h U0h", "C0l U2lj", "C3l U2lj", "C0hl U0l", "C0hl U0h", "C0hl U0hl", "C0h U0hl", "C0h U0lh",
    "U0h C0h", "U0hi C0h", "U0hi C0i", "U0j C0h", "U3j C0mh", "U3j C0h", "U3k C0lj", "U3k C0j",
    "Ta/- C0h", "Ta/- C0hl", "Ta/- C0lh", "Tab/- C0h", "Tab/- C0i", "Tab/- C0hi", "Tab/- C0kh", "Tab/- C0j", "T-a/- C1h", "T-a/- C0h",
    "P0o Ta/-", "P0op Ta/-", "P0op Tb/-", "P0op Tab/-", "P0oo Ta/-", "P0op C0h", "P0op C0j", "P0op C0i",
    "Ta/- U1j", "Ta/- U1h", "Tab/- U2h", "Tab/- U2i", "Tb/- U0m", "Tab/- U1m", "Tabf/- U1m", "U1j Ta/-", "U1m Tg/-", "Bab/-/1l", "Bab/-/1h", "Ba/-/1h", "Bab/-/2h", "Baa/-/2m", "Baa/-/1m",
    "Ta/- Bb/-/1", "Tab/v U2", "Tab/v U1", "Tab/v U0",
};

void entry(void) {
    static const DWORD COLOR[11] = {16, 16, 2, 3, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0};
    static const DWORD DEEP[11] = {16, 16, 2, 3, 45, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    static const DWORD BYTES[6] = {64, USAGE_DEFAULT, BIND_VB | BIND_IB | BIND_SO, 0, 0, 0};
    DWORD i, kind, turn;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11clash: start\r\n");
    open_device();
    for (i = 0; i < 3; i++) {
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, i == 2 ? DEEP : COLOR, NULL, &textures[i]);
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BYTES, NULL, &buffers[i]);
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (i = 0; i < (kind == DEPTH ? 5 : EACH); i++) {
            views[kind][i] = make_view(kind, i);
        }
    }
    for (turn = 0; turn < 3; turn++) {
        put_value("turn", turn);
        done();
        for (i = 0; i < sizeof(SCENES) / sizeof(SCENES[0]); i++) {
            play(SCENES[i]);
        }
    }
    for (turn = 0; turn < 2; turn++) {
        put_value("again", turn);
        done();
        CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
        seed = 20251225;
        for (i = 0; i < STEPS; i++) {
            step();
        }
    }
    put("d3d11clash: end\r\n");
    ExitProcess(42);
}
