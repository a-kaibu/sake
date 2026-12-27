/*
 * ID3D10Device の形の状態を入れた D3D11 の装置の答え: どの面の呼び出しが効くか、D3D10 の面がいつ現れるか。
 */
#include "d3d11paint.h"

typedef DWORD(WINAPI *ASK)(void *object, const IID *iid, void **out);
typedef void(WINAPI *GIVE)(void *object, void **out);
typedef DWORD(WINAPI *MAKE_STATE)(void *device, DWORD flags, const DWORD *levels, DWORD many, DWORD sdk, const IID *iid, DWORD *chosen, void **out);
typedef void(WINAPI *SWAP)(void *context, void *state, void **previous);
typedef void(WINAPI *TOPOLOGY)(void *context, DWORD topology);
typedef void(WINAPI *GET_TOPOLOGY)(void *context, DWORD *topology);
typedef void(WINAPI *GET_SHADER)(void *context, void **shader, void **classes, DWORD *many);
typedef void(WINAPI *GET_RECTS)(void *context, DWORD *many, void *rects);
typedef void(WINAPI *NOTHING)(void *context);
typedef DWORD(WINAPI *DEV_DEFER)(void *device, DWORD flags, void **out);

enum {
    DEVICE_MAKE_STATE = 47,
    SWAP_PS_SET = 9,
    SWAP_TOPOLOGY_SET = 24,
    SWAP_VIEWPORTS_SET = 44,
    SWAP_PS_GET = 74,
    SWAP_TOPOLOGY_GET = 83,
    SWAP_VIEWPORTS_GET = 95,
    SWAP_CLEAR = 110,
    SWAP_STATE = 131,
};

static const IID IID_DEVICE = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID IID_DEVICE1 = {0xa04bfb29, 0x08ef, 0x43d6, {0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86}};
static const IID IID_TEN = {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_TEN1 = {0x9b7e4c8f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_TEN_BUFFER = {0x9b7e4c02, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_TEN_TARGET = {0x9b7e4c08, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_CONTEXT1 = {0xbb2c6faa, 0xb5fb, 0x4082, {0x8e, 0x6b, 0x38, 0x8b, 0x8c, 0xfa, 0x90, 0xe1}};

static void *device1, *context1, *painted;

static DWORD references(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

static void asks(const char *name, void *object, const IID *iid) {
    void *found = (void *)0x11;
    DWORD answer = SLOT(ASK, object, 0)(object, iid, &found);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", found == object);
        put_value("count", SLOT(COUNT, found, RELEASE)(found));
    } else {
        put_value("out", (DWORD)found);
    }
    done();
}

static void *made(const char *name, DWORD flags, const DWORD *levels, DWORD many, DWORD sdk, const IID *iid, int wanted) {
    void *state = (void *)0x11;
    DWORD chosen = 0x11;
    DWORD answer = SLOT(MAKE_STATE, device1, DEVICE_MAKE_STATE)(device1, flags, levels, many, sdk, iid, &chosen, wanted ? &state : NULL);
    put(name);
    put_value("hr", answer);
    put_value("chosen", chosen);
    if (!wanted) {
        put_value("device", references(device));
        done();
        return NULL;
    }
    if (answer != 0) {
        put_value("out", (DWORD)state);
        done();
        return NULL;
    }
    put_value("count", references(state));
    put_value("device", references(device));
    done();
    return state;
}

/* 今の状態の頂点のつなぎ方・画素シェーダー・描く範囲の数。 */
static void now(const char *name) {
    DWORD topology = 0x11, many = 16, classes = 0;
    DWORD rects[16 * 6];
    void *shader = (void *)0x11;
    SLOT(GET_TOPOLOGY, context, SWAP_TOPOLOGY_GET)(context, &topology);
    SLOT(GET_SHADER, context, SWAP_PS_GET)(context, &shader, NULL, &classes);
    SLOT(GET_RECTS, context, SWAP_VIEWPORTS_GET)(context, &many, rects);
    put(name);
    put_value("topology", topology);
    put_value("shader", shader == painted ? 1 : shader == NULL ? 0 : 2);
    put_value("viewports", many);
    if (shader != NULL) {
        SLOT(COUNT, shader, RELEASE)(shader);
    }
    put_value("shader.count", references(painted));
    put_value("device", references(device));
    done();
}

static void topology(DWORD value) { SLOT(TOPOLOGY, context, SWAP_TOPOLOGY_SET)(context, value); }

static void paint(DWORD value) {
    float viewport[6] = {0, 0, 4, 4, 0, 1};
    topology(value);
    use(painted);
    SLOT(RECTS_CALL, context, SWAP_VIEWPORTS_SET)(context, 1, viewport);
}

/* `state` に入れ替え、戻った前の状態を返す。`wanted` が 0 なら前の状態を受けない。 */
static void *swapped(const char *name, void *state, void *known, int wanted) {
    void *previous = (void *)0x11;
    SLOT(SWAP, context1, SWAP_STATE)(context1, state, wanted ? &previous : NULL);
    put(name);
    if (wanted) {
        put_value("null", previous == NULL);
        put_value("known", previous == known);
        if (previous != NULL && previous != (void *)0x11) {
            put_value("count", references(previous));
        }
    }
    if (state != NULL) {
        put_value("state", references(state));
    }
    put_value("device", references(device));
    done();
    return previous;
}

static void *ten_face;

/* D3D10 の面から見た頂点のつなぎ方・画素シェーダー・描く範囲の数と段。 */
static void seen(const char *name) {
    DWORD topology = 0x11, many = 16;
    DWORD rects[16 * 6];
    void *shader = (void *)0x11;
    SLOT(GET_TOPOLOGY, ten_face, 50)(ten_face, &topology);
    SLOT(GIVE, ten_face, 41)(ten_face, &shader);
    SLOT(GET_RECTS, ten_face, 61)(ten_face, &many, rects);
    put(name);
    put_value("topology", topology);
    put_value("shader", shader == NULL ? 0 : shader == (void *)0x11 ? 3 : 1);
    put_value("viewports", many);
    if (shader != NULL && shader != (void *)0x11) {
        SLOT(COUNT, shader, RELEASE)(shader);
    }
    put_value("level", SLOT(COUNT, ten_face, 100)(ten_face));
    put_value("eleven.level", SLOT(COUNT, device, 37)(device));
    done();
}

/* D3D10 の面からバッファを作り、できたものが D3D11 の面にも答えるかを見る。 */
static void limited(const char *name) {
    DWORD desc[5] = {64, 0, 0x80, 0, 0}, structured[5] = {64, 0, 8, 0, 0x40};
    TEXTURE2 wide = {16384, 1, 1, 1, 28, 1, 0, 0, 8, 0, 0};
    void *made_object = NULL, *back = NULL;
    put(name);
    put_value("unordered", SLOT(DWORD(WINAPI *)(void *, const DWORD *, const void *, void **), ten_face, 71)(ten_face, desc, NULL, &made_object));
    put_value("structured", SLOT(DWORD(WINAPI *)(void *, const DWORD *, const void *, void **), ten_face, 71)(ten_face, structured, NULL, &made_object));
    put_value("wide", SLOT(DWORD(WINAPI *)(void *, const TEXTURE2 *, const void *, void **), ten_face, 73)(ten_face, &wide, NULL, &made_object));
    desc[2] = 1;
    put_value("plain", SLOT(DWORD(WINAPI *)(void *, const DWORD *, const void *, void **), ten_face, 71)(ten_face, desc, NULL, &made_object));
    done();
    SLOT(GIVE, made_object, 3)(made_object, &back);
    line(" given.device", back == ten_face ? 2 : back == NULL ? 0 : 1);
    if (back != NULL) {
        SLOT(COUNT, back, RELEASE)(back);
    }
    SLOT(COUNT, made_object, RELEASE)(made_object);
}

/* D3D10 の面の 2D テクスチャの作成: 段で変わる形式と、10 と 11 で意味の違う旗。 */
static void shaped(const char *name, DWORD format, DWORD bind, DWORD misc) {
    TEXTURE2 desc = {4, 4, 1, 1, format, 1, 0, 0, bind, 0, misc};
    void *made_object = NULL;
    put(name);
    DWORD answer = SLOT(DWORD(WINAPI *)(void *, const TEXTURE2 *, const void *, void **), ten_face, 73)(ten_face, &desc, NULL, &made_object);
    put_value("hr", answer);
    done();
    if (answer == 0) {
        SLOT(COUNT, made_object, RELEASE)(made_object);
    }
}

static void flagged(void) {
    shaped("shaped.bc7", 98, 8, 0);
    shaped("shaped.exponent", 67, 0x20, 0);
    shaped("shaped.565", 85, 8, 0);
    shaped("shaped.0x10", 28, 0x28, 0x10);
    shaped("shaped.0x20", 87, 0x28, 0x20);
    shaped("shaped.0x100", 28, 0x28, 0x100);
    shaped("shaped.0x200", 87, 0x28, 0x200);
}

static void buffered(const char *name) {
    DWORD desc[5] = {64, 0, 1, 0, 0};
    void *made_buffer = NULL;
    DWORD answer = SLOT(DWORD(WINAPI *)(void *, const DWORD *, const void *, void **), ten_face, 71)(ten_face, desc, NULL, &made_buffer);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("count", references(made_buffer));
        put_value("device", references(device));
        done();
        asks(" ask.ten", made_buffer, &IID_TEN_BUFFER);
        SLOT(COUNT, made_buffer, RELEASE)(made_buffer);
    } else {
        done();
    }
}

void entry(void) {
    static const DWORD both[1] = {0xb000}, low[1] = {0xa000};
    void *eleven, *ten, *start, *ten_view = NULL, *back = NULL;
    TARGET painted_target, other;
    static DWORD green[16];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    painted = shader(PS_PASS, sizeof PS_PASS);
    line("device1", SLOT(ASK, device, 0)(device, &IID_DEVICE1, &device1));
    line("context1", SLOT(ASK, context, 0)(context, &IID_CONTEXT1, &context1));
    asks("early.ten1", device, &IID_TEN1);
    eleven = made("eleven", 1, both, 1, 7, &IID_DEVICE, 1);
    asks("after.eleven", device, &IID_TEN1);
    ten = made("ten", 1, low, 1, 7, &IID_TEN1, 1);
    asks("after.ten", device, &IID_TEN1);
    line("ten.gone", SLOT(COUNT, ten, RELEASE)(ten));
    asks("after.gone", device, &IID_TEN1);
    asks("after.gone.old", device, &IID_TEN);
    ten = made("ten.again", 1, low, 1, 7, &IID_TEN1, 1);
    line("ten.face", SLOT(ASK, device, 0)(device, &IID_TEN1, &ten_face));

    /* D3D11 の状態の間の D3D10 の面。 */
    paint(4);
    seen("eleven.seen");
    SLOT(TOPOLOGY, ten_face, 18)(ten_face, 2);
    now("eleven.after.set");
    seen("eleven.seen.set");
    buffered("eleven.buffer");
    limited("eleven.limit");
    flagged();
    painted_target = target(4, 4, 28);
    other = target(4, 4, 28);
    clear(&painted_target, 1, 0, 0, 1);
    clear(&other, 0, 0, 1, 1);
    line("view.ten", SLOT(ASK, painted_target.view, 0)(painted_target.view, &IID_TEN_TARGET, &ten_view));
    {
        static const float white[4] = {1, 1, 1, 1};
        SLOT(CLEAR_COLOR, ten_face, 35)(ten_face, ten_view, white);
    }
    show("eleven.ten.clear", &painted_target, 1);

    /* D3D10 の状態の間の両方の面。 */
    start = swapped("swap.ten", ten, NULL, 1);
    seen("ten.seen");
    for (i = 0; i < 16; i++) {
        green[i] = 0xff00ff00;
    }
    {
        static const float yellow[4] = {1, 1, 0, 1};
        CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, painted_target.view, yellow);
    }
    swapped("swap.check", start, ten, 1);
    show("ten.eleven.clear", &painted_target, 1);
    swapped("swap.ten.2", ten, start, 1);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, painted_target.memory, 0, NULL, green, 16, 0);
    swapped("swap.check.2", start, ten, 1);
    show("ten.eleven.update", &painted_target, 1);
    swapped("swap.ten.3", ten, start, 1);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, painted_target.memory, other.memory);
    swapped("swap.check.3", start, ten, 1);
    show("ten.eleven.copy", &painted_target, 1);
    swapped("swap.ten.4", ten, start, 1);
    {
        static const float white[4] = {1, 1, 1, 1};
        SLOT(CLEAR_COLOR, ten_face, 35)(ten_face, ten_view, white);
    }
    swapped("swap.check.4", start, ten, 1);
    show("ten.ten.clear", &painted_target, 1);
    swapped("swap.ten.5", ten, start, 1);
    SLOT(TOPOLOGY, ten_face, 18)(ten_face, 3);
    buffered("ten.buffer");
    limited("ten.limit");
    seen("ten.seen.set");
    line("removed", SLOT(COUNT, ten_face, 63)(ten_face));
    swapped("swap.home", start, ten, 1);
    seen("home.seen");
    (void)back;
    (void)eleven;
    ExitProcess(42);
}
