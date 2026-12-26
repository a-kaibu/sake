/*
 * DirectDraw の面の寿命と版ごとの参照と貼り付けとロックへ、乱数の呼び出しの列を当てる (docs/sequence.md)。
 *
 * システムメモリの面 (普通・3D の描画先・Z バッファ・ミップのあるテクスチャ) を作り、版を問い合わせ、足し、手放し、貼り付け、外し、
 * たどり、開いて閉じ、失ったかを聞いて戻す。一手ごとに、答えと、持っている版の参照の数と、付いている面と、DirectDraw の参照の数を書く。
 */
#define OUT_HELD 4096
#include "ddface.h"

enum { SLOTS = 4, SHAPES = 4, VERSIONS = 5, STEPS = 30, ROUNDS = 12 };

/* 一手。`face` は版、`shape` は作る面の形、`caps` はたどる性質。 */
typedef struct {
    DWORD act, at, other, face, shape, caps;
} OP;

#include "sequence.h"

#define SYSTEM 0x800u
#define ZBUFFER 0x20000u
#define BAD_SURFACE 0x5a5a5a5au

static const DWORD CAPS[SHAPES] = {0x40 | SYSTEM, 0x2040 | SYSTEM, ZBUFFER | SYSTEM, 0x401008 | SYSTEM};
static const DWORD ASKED[5] = {ZBUFFER, 0x1000, 0x400000, 0x40, 0x2000};

static void *root;
/* 面の番号ごとの、版ごとのインターフェイスと、このゲストが持つ参照の数。版 0 が面の版 7。 */
static void *faces[SLOTS][VERSIONS];
static DWORD counts[SLOTS][VERSIONS];
static DWORD shapes[SLOTS];
/* 作った面の通し番号。面ごとに私的なデータとして持たせ、列挙で返る面を番地でなく通し番号で呼ぶ (消えた面の番地は使い回される)。 */
static DWORD serials[SLOTS];
static DWORD made_count;
static const GUID SERIAL = {0x8c3b2f11, 0x5a2e, 0x4c1d, {0x9a, 0x61, 0x2b, 0x7d, 0x44, 0x10, 0x3e, 0x05}};

/* 版の番号 (0 から) の、FACES の番号。 */
static const DWORD FACE_OF[VERSIONS] = {5, 1, 2, 3, 4};

typedef HRESULT(WINAPI *CREATE)(void *self, void *desc, void **surface, void *outer);
typedef HRESULT(WINAPI *ATTACH)(void *self, void *other);
typedef HRESULT(WINAPI *DETACH)(void *self, DWORD flags, void *other);
typedef HRESULT(WINAPI *ATTACHED)(void *self, DWORD *caps, void **other);
typedef HRESULT(WINAPI *ENUMERATE)(void *self, void *context, void *call);
typedef HRESULT(WINAPI *LOCK)(void *self, void *rect, void *desc, DWORD flags, HANDLE event);
typedef HRESULT(WINAPI *UNLOCK)(void *self, void *rect);

/* 持っている版のうち、番号の一番小さいもの。一つも無ければ VERSIONS。 */
static DWORD held_face(DWORD at) {
    DWORD face;
    for (face = 0; face < VERSIONS && counts[at][face] == 0; face++) {
    }
    return face;
}

typedef HRESULT(WINAPI *KEEP)(void *self, const GUID *tag, void *data, DWORD size, DWORD flags);
typedef HRESULT(WINAPI *KEPT)(void *self, const GUID *tag, void *data, DWORD *size);

/* 通し番号の面 (「#5」)。それを持っている番号の版の番地と同じなら、番号と版も続ける (「#5=2.s3」)。 */
static void named(void *surface) {
    void *seventh = NULL;
    DWORD serial = 0, size = sizeof serial, at, face;
    if (ask(surface, FACE_OF[0], &seventh) != 0) {
        put("?");
        return;
    }
    ((KEPT)SLOT(seventh, 41))(seventh, &SERIAL, &serial, &size);
    release(seventh);
    put("#");
    put_hex(serial);
    for (at = 0; at < SLOTS; at++) {
        for (face = 0; face < VERSIONS && serials[at] == serial; face++) {
            if (faces[at][face] == surface) {
                char name[2] = {(char)('0' + at), 0};
                put("=");
                put(name);
                put(".");
                put(FACES[FACE_OF[face]].name);
                return;
            }
        }
    }
}

static HRESULT WINAPI listed(void *surface, void *description, void *context) {
    (void)description;
    (void)context;
    put(" ");
    named(surface);
    release(surface);
    return 1;
}

static void number(DWORD value) {
    char text[2] = {(char)(value < 10 ? '0' + value : '+'), 0};
    put(text);
}

static void all(void) {
    DWORD at, face;
    for (at = 0; at < SLOTS; at++) {
        put(" |");
        face = held_face(at);
        if (face == VERSIONS) {
            continue;
        }
        for (face = 0; face < VERSIONS; face++) {
            put(" ");
            if (counts[at][face] == 0) {
                put("-");
            } else {
                number(refs(faces[at][face]));
            }
        }
        face = held_face(at);
        put(" lost=");
        put_hex((DWORD)((CALL1)SLOT(faces[at][face], 24))(faces[at][face]));
        put(" with");
        ((ENUMERATE)SLOT(faces[at][face], 9))(faces[at][face], NULL, (void *)listed);
    }
    put(" dd=");
    number(refs(root));
    put("\r\n");
}

static void create(DWORD at, DWORD shape) {
    void *made = NULL;
    HRESULT hr;
    DWORD i, face;
    clear(0x7c);
    desc[1] = 7;
    desc[2] = 16;
    desc[3] = 16;
    if (shape == 2) {
        desc[1] |= 0x1000;
        desc[18] = 32;
        desc[19] = 0x400;
        desc[21] = 16;
        desc[23] = 0xffff;
    }
    if (shape == 3) {
        desc[1] |= 0x20000;
        desc[6] = 3;
    }
    desc[26] = CAPS[shape];
    hr = ((CREATE)SLOT(root, 6))(root, desc, &made, NULL);
    word("create", (DWORD)hr);
    if (hr != 0) {
        return;
    }
    /* 消えた面と同じ番地に作られても取り違えないように、同じ番地の古い名前を消す。 */
    for (face = 0; face < VERSIONS; face++) {
        faces[at][face] = NULL;
    }
    for (i = 0; i < SLOTS; i++) {
        for (face = 0; face < VERSIONS; face++) {
            if (faces[i][face] == made) {
                faces[i][face] = NULL;
            }
        }
    }
    faces[at][0] = made;
    counts[at][0] = 1;
    shapes[at] = shape;
    serials[at] = ++made_count;
    ((KEEP)SLOT(made, 40))(made, &SERIAL, &serials[at], sizeof serials[at], 0);
}

/* 版を問い合わせ、できたインターフェイスの参照を持つ。 */
static void query(DWORD at, DWORD from, DWORD face) {
    void *got = NULL;
    HRESULT hr = ask(faces[at][from], FACE_OF[face], &got);
    word("query", (DWORD)hr);
    if (hr == 0) {
        word("same", got == faces[at][face]);
        faces[at][face] = got;
        counts[at][face]++;
    }
}

static void attached(DWORD at, DWORD from, DWORD caps) {
    DWORD asked[4] = {0, 0, 0, 0};
    void *got = (void *)BAD_SURFACE;
    HRESULT hr;
    asked[0] = ASKED[caps];
    hr = ((ATTACHED)SLOT(faces[at][from], 12))(faces[at][from], asked, &got);
    word("attached", (DWORD)hr);
    if (hr == 0) {
        put(" ");
        named(got);
        word("left", release(got));
    }
}

static void plan(OP *op) {
    op->act = roll(16);
    op->at = roll(SLOTS);
    op->other = roll(SLOTS);
    op->face = roll(VERSIONS);
    op->shape = roll(SHAPES);
    op->caps = roll(5);
}

static void run(const OP *op) {
    DWORD at = op->at, from, other;
    void *here;
    word("", at);
    from = held_face(at);
    if (from == VERSIONS) {
        create(at, op->shape);
        return;
    }
    here = faces[at][from];
    if (op->act < 3) {
        DWORD face = counts[at][op->face] != 0 ? op->face : from;
        counts[at][face]--;
        word("release", release(faces[at][face]));
    } else if (op->act == 3) {
        ((CALL1)SLOT(here, 1))(here);
        counts[at][from]++;
    } else if (op->act < 6) {
        query(at, from, op->face);
    } else if (op->act < 9) {
        /* 貼り付けるのは Z バッファだけで、Z バッファには貼らない (面の輪を作らない)。 */
        other = held_face(op->other);
        if (other == VERSIONS || shapes[op->other] != 2 || shapes[at] == 2) {
            put(" skip");
        } else if (op->act < 8) {
            word("attach", (DWORD)((ATTACH)SLOT(here, 3))(here, faces[op->other][other]));
        } else {
            word("detach", (DWORD)((DETACH)SLOT(here, 8))(here, 0, faces[op->other][other]));
        }
    } else if (op->act < 11) {
        attached(at, from, op->caps);
    } else if (op->act < 13) {
        clear(from == 0 || from == 4 ? 0x7c : 0x6c);
        word("lock", (DWORD)((LOCK)SLOT(here, 25))(here, NULL, desc, 1, NULL));
    } else if (op->act < 15) {
        word("unlock", (DWORD)((UNLOCK)SLOT(here, 32))(here, NULL));
    } else {
        word("restore", (DWORD)((CALL1)SLOT(here, 27))(here));
    }
}

static void fresh(void) {
}

static void drop(void) {
    DWORD at, face;
    for (at = 0; at < SLOTS; at++) {
        for (face = 0; face < VERSIONS; face++) {
            for (; counts[at][face] != 0; counts[at][face]--) {
                word("last", release(faces[at][face]));
            }
        }
    }
    for (at = 0; at < SLOTS; at++) {
        for (face = 0; face < VERSIONS; face++) {
            faces[at][face] = NULL;
        }
    }
    put(" dd=");
    number(refs(root));
    put("\r\n");
}

void entry(void) {
    begin("ddrandom");
    DirectDrawCreateEx(NULL, &root, &ROOTS[0].iid, NULL);
    ((LEVEL)SLOT(root, 20))(root, NULL, 8);
    play(ROUNDS);
    word("dd", release(root));
    put("\r\n");
    finish("ddrandom");
}
