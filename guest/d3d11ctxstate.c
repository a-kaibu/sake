/*
 * ID3D11Device1::CreateDeviceContextState と ID3D11DeviceContext1::SwapDeviceContextState の答え: 作れる引数、
 * 状態の入れ替わり、参照の数、問い合わせ。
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

static const IID IID_CHILD = {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}};
static const IID IID_STATE = {0x5c1e0d8a, 0x7c23, 0x48f9, {0x8c, 0x59, 0xa9, 0x29, 0x58, 0xce, 0xff, 0x11}};
static const IID IID_DEVICE = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID IID_DEVICE1 = {0xa04bfb29, 0x08ef, 0x43d6, {0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86}};
static const IID IID_CONTEXT = {0xc0bfa96c, 0xe089, 0x44fb, {0x8e, 0xaf, 0x26, 0xf8, 0x79, 0x61, 0x90, 0xda}};
static const IID IID_CONTEXT1 = {0xbb2c6faa, 0xb5fb, 0x4082, {0x8e, 0x6b, 0x38, 0x8b, 0x8c, 0xfa, 0x90, 0xe1}};
static const IID IID_TEN = {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_TEN1 = {0x9b7e4c8f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};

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

/* 別の装置 (WARP) を `creation` の旗で作り、状態を二つの旗で作る。 */
static void on(const char *name, DWORD creation) {
    static const DWORD levels[] = {0xB000};
    void *other = NULL, *other1 = NULL, *state;
    DWORD level = 0, flags, answer = D3D11CreateDevice(NULL, 5, NULL, creation, levels, 1, 7, &other, &level, NULL);
    line(name, answer);
    if (answer != 0) {
        return;
    }
    SLOT(ASK, other, 0)(other, &IID_DEVICE1, &other1);
    for (flags = 0; flags < 2; flags++) {
        DWORD chosen = 0x11;
        state = (void *)0x11;
        answer = SLOT(MAKE_STATE, other1, DEVICE_MAKE_STATE)(other1, flags, levels, 1, 7, &IID_DEVICE, &chosen, &state);
        put(flags == 0 ? " zero" : " one");
        put_value("hr", answer);
        put_value("chosen", chosen);
        done();
        if (answer == 0) {
            SLOT(COUNT, state, RELEASE)(state);
        }
    }
    {
        void *deferred = NULL, *deferred1 = NULL, *previous = (void *)0x11;
        DWORD chosen = 0x11;
        state = NULL;
        answer = SLOT(DEV_DEFER, other, 27)(other, 0, &deferred);
        line(" deferred", answer);
        if (answer == 0) {
            line(" deferred1", SLOT(ASK, deferred, 0)(deferred, &IID_CONTEXT1, &deferred1));
            answer = SLOT(MAKE_STATE, other1, DEVICE_MAKE_STATE)(other1, creation, levels, 1, 7, &IID_DEVICE, &chosen, &state);
            SLOT(SWAP, deferred1, SWAP_STATE)(deferred1, state, &previous);
            put(" deferred.swap");
            put_value("out", (DWORD)previous);
            put_value("state", references(state));
            done();
            SLOT(SWAP, deferred1, SWAP_STATE)(deferred1, NULL, NULL);
            line(" deferred.null", references(state));
            SLOT(COUNT, state, RELEASE)(state);
            SLOT(COUNT, deferred1, RELEASE)(deferred1);
            SLOT(COUNT, deferred, RELEASE)(deferred);
        }
    }
    SLOT(COUNT, other1, RELEASE)(other1);
    SLOT(COUNT, other, RELEASE)(other);
}

static void elsewhere(void) {
    on("plain", 0);
    on("single", 1);
}

static void *ten_face;

/* D3D10 の装置から見た頂点のつなぎ方・画素シェーダー・描く範囲の数。 */
static void seen(const char *name) {
    DWORD topology = 0x11, many = 16;
    DWORD rects[16 * 6];
    void *shader = (void *)0x11;
    SLOT(GET_TOPOLOGY, ten_face, 50)(ten_face, &topology);
    SLOT(GIVE, ten_face, 41)(ten_face, &shader);
    SLOT(GET_RECTS, ten_face, 61)(ten_face, &many, rects);
    put(name);
    put_value("topology", topology);
    put_value("shader", shader == painted ? 1 : shader == NULL ? 0 : 2);
    put_value("viewports", many);
    if (shader != NULL && shader != (void *)0x11) {
        SLOT(COUNT, shader, RELEASE)(shader);
    }
    done();
}

/* 段の並び `levels` で状態を作り、選んだ段だけを出す。 */
static void level(const char *name, const DWORD *levels, DWORD many, const IID *iid) {
    void *state = (void *)0x11;
    DWORD chosen = 0x11;
    DWORD answer = SLOT(MAKE_STATE, device1, DEVICE_MAKE_STATE)(device1, 1, levels, many, 7, iid, &chosen, &state);
    put(name);
    put_value("hr", answer);
    put_value("chosen", chosen);
    done();
    if (answer == 0) {
        SLOT(COUNT, state, RELEASE)(state);
    }
}

static void levels(void) {
    static const DWORD rising[2] = {0x9100, 0xb100}, lower[2] = {0xb000, 0xb100}, lead[2] = {0x1234, 0xb000}, tail[2] = {0xb000, 0x1234};
    static const DWORD c000[1] = {0xc000}, c200[1] = {0xc200}, a100[1] = {0xa100}, pair[2] = {0xa000, 0xa100}, nine[1] = {0x9300}, mixed[2] = {0xb000, 0xa000};
    level("level.rising", rising, 2, &IID_DEVICE);
    level("level.lower", lower, 2, &IID_DEVICE);
    level("level.lead", lead, 2, &IID_DEVICE);
    level("level.tail", tail, 2, &IID_DEVICE);
    level("level.c000", c000, 1, &IID_DEVICE);
    level("level.c200", c200, 1, &IID_DEVICE);
    level("level.one", a100, 1, &IID_DEVICE1);
    level("ten1.a100", a100, 1, &IID_TEN1);
    level("ten1.pair", pair, 2, &IID_TEN1);
    level("ten1.nine", nine, 1, &IID_TEN1);
    level("ten1.mixed", mixed, 2, &IID_TEN1);
    level("ten.a100", a100, 1, &IID_TEN);
    level("ten.nine", nine, 1, &IID_TEN);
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

void entry(void) {
    static const DWORD both[2] = {0xb100, 0xb000}, low[2] = {0x9100, 0xa000}, odd[1] = {0x1234}, high[2] = {0xc100, 0xb000};
    void *first, *second, *ten, *start, *back, *deferred = NULL, *deferred1 = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    painted = shader(PS_PASS, sizeof PS_PASS);
    line("device1", SLOT(ASK, device, 0)(device, &IID_DEVICE1, &device1));
    line("context1", SLOT(ASK, context, 0)(context, &IID_CONTEXT1, &context1));
    line("device.count", references(device));
    asks("early.ten", device, &IID_TEN);
    asks("early.ten1", device, &IID_TEN1);
    levels();

    made("one.zero.first", 0, both + 1, 1, 7, &IID_DEVICE1, 1);
    elsewhere();
    made("one.zero", 1, both + 1, 1, 7, &IID_DEVICE1, 1);
    made("one.one", 1, both, 1, 7, &IID_DEVICE1, 1);
    made("one.both", 1, both, 2, 7, &IID_DEVICE1, 1);
    made("eleven", 1, both, 2, 7, &IID_DEVICE, 1);
    made("eleven.zero", 1, both + 1, 1, 7, &IID_DEVICE, 1);
    made("low", 1, low, 2, 7, &IID_DEVICE, 1);
    made("high", 1, high, 2, 7, &IID_DEVICE, 1);
    made("odd", 1, odd, 1, 7, &IID_DEVICE, 1);
    made("none", 1, both, 0, 7, &IID_DEVICE, 1);
    made("sdk.six", 1, both, 2, 6, &IID_DEVICE, 1);
    made("sdk.zero", 1, both, 2, 0, &IID_DEVICE, 1);
    made("flag.one", 1, both, 2, 7, &IID_DEVICE, 1);
    made("flag.two", 2, both, 2, 7, &IID_DEVICE, 1);
    made("flag.high", 0x80000000, both, 2, 7, &IID_DEVICE, 1);
    made("iid.nothing", 1, both, 2, 7, &IID_NOTHING, 1);
    made("iid.context", 1, both, 2, 7, &IID_CONTEXT, 1);
    made("iid.unknown", 1, both, 2, 7, &IID_UNKNOWN, 1);
    made("no.out", 1, both, 2, 7, &IID_DEVICE, 0);
    made("no.out.bad", 1, odd, 1, 7, &IID_DEVICE, 0);

    first = made("make", 1, both + 1, 1, 7, &IID_DEVICE, 1);
    second = made("make.again", 1, both + 1, 1, 7, &IID_DEVICE, 1);
    line("make.distinct", first != second);
    if (first == NULL || second == NULL) {
        ExitProcess(42);
    }
    asks("ask.state", first, &IID_STATE);
    asks("ask.child", first, &IID_CHILD);
    asks("ask.context", first, &IID_CONTEXT);
    SLOT(GIVE, first, CHILD_DEVICE)(first, &back);
    line("state.device", back == device);
    SLOT(COUNT, back, RELEASE)(back);
    paint(4);
    now("before");
    start = swapped("swap.first", first, NULL, 1);
    now("in.first");
    paint(2);
    swapped("swap.back", start, first, 1);
    now("in.start");
    swapped("swap.blind", first, NULL, 0);
    now("in.first.again");
    swapped("swap.same", first, first, 1);
    now("after.same");
    SLOT(NOTHING, context, SWAP_CLEAR)(context);
    now("cleared");
    swapped("swap.start", start, first, 1);
    now("kept");
    swapped("swap.first.cleared", first, start, 1);
    now("first.cleared");
    topology(3);
    line("release.current", SLOT(COUNT, first, RELEASE)(first));
    now("released");
    back = swapped("swap.from.released", start, first, 1);
    put("revived");
    put_value("count", references(back));
    done();
    swapped("swap.to.released", back, start, 1);
    now("revived.in");
    swapped("swap.home", start, back, 1);
    line("release.revived", SLOT(COUNT, back, RELEASE)(back));

    {
        void *lost = made("lost", 1, both + 1, 1, 7, &IID_DEVICE, 1);
        void *old = swapped("swap.lost", lost, start, 1);
        line("lost.release", SLOT(COUNT, lost, RELEASE)(lost));
        line("lost.device", references(device));
        topology(1);
        back = swapped("swap.from.lost", old, lost, 1);
        now("home.from.lost");
        if (back != NULL) {
            put("lost.back");
            put_value("count", references(back));
            done();
            swapped("swap.lost.again", back, old, 1);
            now("lost.again");
            swapped("swap.home.again", start, back, 1);
            line("lost.last", SLOT(COUNT, back, RELEASE)(back));
            line("lost.device.last", references(device));
        }
    }

    ten = made("ten", 1, low + 1, 1, 7, &IID_TEN1, 1);
    made("ten.old", 1, low + 1, 1, 7, &IID_TEN, 1);
    made("ten.high", 1, both, 2, 7, &IID_TEN1, 1);
    asks("ask.ten.device", device, &IID_TEN1);
    line("ten.face", SLOT(ASK, device, 0)(device, &IID_TEN1, &ten_face));
    asks("late.ten", device, &IID_TEN);
    now("before.ten");
    seen("seen.before");
    SLOT(TOPOLOGY, ten_face, 18)(ten_face, 2);
    now("set.through.ten");
    seen("seen.set");
    swapped("swap.ten", ten, start, 1);
    now("in.ten");
    seen("seen.in");
    SLOT(TOPOLOGY, ten_face, 18)(ten_face, 1);
    {
        DWORD viewport[6] = {0, 0, 2, 2, 0, 0x3f800000};
        SLOT(RECTS_CALL, ten_face, 30)(ten_face, 1, viewport);
    }
    seen("seen.in.set");
    now("in.ten.after.set");
    topology(5);
    use(painted);
    now("set.in.ten");
    SLOT(NOTHING, context, SWAP_CLEAR)(context);
    swapped("swap.from.ten", start, ten, 1);
    now("after.ten");
    seen("seen.after");
    swapped("swap.ten.again", ten, start, 1);
    now("in.ten.again");
    seen("seen.again");
    SLOT(NOTHING, ten_face, 69)(ten_face);
    seen("seen.cleared");
    swapped("swap.end", start, ten, 1);
    now("end");
    swapped("swap.null", NULL, start, 1);
    now("after.null");
    {
        static const DWORD nine[1] = {0x9100};
        void *small = made("small", 1, nine, 1, 7, &IID_DEVICE, 1);
        DWORD answer = SLOT(MAKE_STATE, device1, DEVICE_MAKE_STATE)(device1, 1, nine, 1, 7, &IID_DEVICE, NULL, NULL);
        line("no.chosen.no.out", answer);
        swapped("swap.small", small, start, 1);
        line("small.level", SLOT(COUNT, device, 37)(device));
        {
            TEXTURE2 wide = {4096, 4, 1, 1, 28, {1, 0}, 0, 8, 0, 0};
            void *made_texture = NULL;
            DWORD (WINAPI *create)(void *, const TEXTURE2 *, const INITIAL *, void **) = SLOT(DWORD(WINAPI *)(void *, const TEXTURE2 *, const INITIAL *, void **), device, 5);
            line("small.wide", create(device, &wide, NULL, &made_texture));
            if (made_texture != NULL) {
                release(made_texture);
            }
        }
        paint(5);
        now("small.painted");
        swapped("swap.from.small", start, small, 1);
        now("after.small");
        line("after.level", SLOT(COUNT, device, 37)(device));
    }
    ExitProcess(42);
}
