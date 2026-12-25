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

/* X=ClearState, T描く先/深さ, U番 書く口 (描く先を残す), B描く先/深さ/番 書く口, V描く先/深さ/番 (書く口を残す), C番 計算の書く口, P番 画素の読む口, N見え方を作り直す */
static void play(const char *text) {
    void *targets[8], *list[8], *depth = NULL;
    DWORD many, count, first;
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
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
        if (act == 'T' || act == 'B' || act == 'V') {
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
        if (act == 'V') {
            CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, many, targets, depth, first, KEEP, NULL, NULL);
        } else if (act == 'B' || act == 'U') {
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
    "Ta/- Bb/-/1", "Bab/-/0m", "Ba-b/-/1m", "Ba-b/-/2m",
    "U1m Vab/-/1", "U1m Vab/-/0", "U1m Vab/-/3", "U0m Va/-/0", "U0mn Vab/-/2", "U1mn Va/v/0", "U1m V-b/-/0", "U1m V/-/0", "U2i Vab/-/2", "U1h V-a/-/0", "U1m Vb-/-/0", "U1mn Vab/-/0", "U1mn V--/-/0", "U2m Va--/-/0", "U0mn V-b/-/0", "U0-n Va/-/0",
    /* 断られた計算の段の呼び出しの後の、重なりの調べ方。 */
    "C2hl C2nn", "C2hl C2nn U2lj", "C1im C0ik Tb/-", "C0hil C0mm-", "C0hil C0mm- Ta/-", "C0hil C0mm- Tb/-", "C0hil C0m-m Ta/-", "C0hil C0mm Ta/-", "C0hilm C0nn-- C3- Ta/-",
    "C0hi C0nn Ta/- P0o", "C0hi C0nn P0o", "C0hi C0nn P0op", "C0hi C0nn P0op Ta/-", "C0h C0hh Ta/-", "C0h C0hh X Taa/-", "C0hi C0nn X Ta/- P0o", "C0hi C0nn X T-/- Tab/- C0h",
    "C0h C0hh X Ta/- P0o", "C0h C1ii Ta/-", "C0h X Taa/-", "Tab/v U2", "Tab/v U1", "Tab/v U0",
};

/* 標本の数だけが違う二つの描く先を、どちらの順でも渡す。 */
static void samples(void) {
    void *made[2] = {NULL, NULL}, *given[2], *found[2] = {NULL, NULL}, *texture;
    DWORD desc[11] = {16, 16, 1, 1, 28, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0}, i, turn;
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    for (i = 0; i < 2; i++) {
        desc[5] = i == 0 ? 1 : 4;
        put_value("texture", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &texture));
        put_value("target", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture, NULL, &made[i]));
        SLOT(COUNT, texture, RELEASE)(texture);
    }
    for (turn = 0; turn < 3; turn++) {
        given[0] = made[turn & 1];
        given[1] = made[1 - (turn & 1)];
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, turn == 2 ? 1 : 2, given, NULL);
        CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 2, found, NULL);
        put(" ");
        for (i = 0; i < 2; i++) {
            put(found[i] == NULL ? "-" : found[i] == made[0] ? "0" : found[i] == made[1] ? "1" : "?");
            if (found[i] != NULL) {
                SLOT(COUNT, found[i], RELEASE)(found[i]);
            }
        }
    }
    done();
}

/* 三つの頂点の口の、空の口とバッファの付いた口の全ての組で、ClearState の後に残る歩幅とずれ。 */
static void words(void) {
    DWORD turn, i, strides[3], offsets[3];
    void *list[3];
    for (turn = 0; turn < 16; turn++) {
        /* 組の間では、全ての口にバッファを付けてから空にする。 */
        DWORD bound = (turn & 1) != 0 ? turn >> 1 : 7;
        for (i = 0; i < 3; i++) {
            list[i] = (bound >> i & 1) != 0 ? buffers[i] : NULL;
            strides[i] = 16 * (i + 1);
            offsets[i] = 4 * (i + 1);
        }
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 3, list, strides, offsets);
        CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
        CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 3, list, strides, offsets);
        put_value("bound", bound);
        row(list, 3);
        put_words(strides, 3);
        put_words(offsets, 3);
        done();
    }
}

void entry(void) {
    static const DWORD COLOR[11] = {16, 16, 2, 3, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0};
    static const DWORD DEEP[11] = {16, 16, 2, 3, 45, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    static const DWORD BYTES[6] = {64, USAGE_DEFAULT, BIND_VB | BIND_IB | BIND_SO, 0, 0, 0};
    DWORD i, kind;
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
    for (i = 0; i < sizeof(SCENES) / sizeof(SCENES[0]); i++) {
        play(SCENES[i]);
    }
    samples();
    words();
    put("d3d11clash: end\r\n");
    ExitProcess(42);
}
