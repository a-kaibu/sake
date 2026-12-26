/* Direct3D 8 の状態の塊と、二つの段から取得したテクスチャの参照を一手ごとに読む。 */
#define OUT_HELD 1024
#define STEPS 32
typedef struct {
    unsigned action, stage, texture, kind, value;
} OP;
#include "sequence.h"
#include "d3d8.h"

enum { BLEND = 27, LIGHTING = 137 };
static HWND window;
static void *d3d, *dev, *textures[2], *saved[2];
static DWORD token;
static BOOL live;

static void plan(OP *op) {
    op->action = roll(9);
    op->stage = roll(2);
    op->texture = roll(3);
    op->kind = 1 + roll(3);
    op->value = roll(2);
}

static void result(DWORD hr) {
    put(" ");
    put_hex(hr);
}

static void name(void *texture) {
    put(!texture ? "-" : texture == textures[0] ? "A" : texture == textures[1] ? "B" : "?");
}

static void release_held(DWORD stage) {
    if (saved[stage]) {
        put(" release");
        name(saved[stage]);
        result(SLOT(CALL0, saved[stage], TEXTURE8_RELEASE)(saved[stage]));
        saved[stage] = NULL;
    }
}

static void erase(void) {
    if (live) {
        DWORD hr = SLOT(CALL1, dev, DEVICE8_DELETE_STATE_BLOCK)(dev, token);
        put(" delete");
        result(hr);
        live = hr != 0;
    }
}

static void run(const OP *op) {
    DWORD stage = op->stage;
    void *texture = op->texture < 2 ? textures[op->texture] : NULL;
    DWORD hr;
    switch (op->action) {
    case 0:
    case 1:
        put(stage ? "set1 " : "set0 ");
        name(texture);
        result(SLOT(CALL2, dev, DEVICE8_SET_TEXTURE)(dev, stage, (DWORD)texture));
        break;
    case 2:
        put(stage ? "hold1" : "hold0");
        release_held(stage);
        saved[stage] = NULL;
        hr = SLOT(CALL2, dev, DEVICE8_GET_TEXTURE)(dev, stage, (DWORD)&saved[stage]);
        result(hr);
        if (hr) {
            saved[stage] = NULL;
        }
        break;
    case 3:
        put(stage ? "drop1" : "drop0");
        release_held(stage);
        break;
    case 4:
    case 5: {
        DWORD state = op->action == 4 ? BLEND : LIGHTING;
        put(state == BLEND ? "blend" : "light");
        result(op->value);
        result(SLOT(CALL2, dev, DEVICE8_SET_RENDER_STATE)(dev, state, op->value));
        break;
    }
    case 6:
        put("replace");
        erase();
        if (!live) {
            put(" create");
            result(op->kind);
            token = 0;
            hr = SLOT(CALL2, dev, DEVICE8_CREATE_STATE_BLOCK)(dev, op->kind, (DWORD)&token);
            result(hr);
            live = hr == 0;
        }
        break;
    case 7:
    case 8:
        put(op->action == 7 ? "capture" : "apply");
        if (live) {
            DWORD slot = op->action == 7 ? DEVICE8_CAPTURE_STATE_BLOCK : DEVICE8_APPLY_STATE_BLOCK;
            result(SLOT(CALL1, dev, slot)(dev, token));
        } else {
            put(" empty");
        }
        break;
    }
}

static void state(DWORD id) {
    DWORD value = 0xCCCCCCCCu;
    DWORD hr = SLOT(CALL2, dev, DEVICE8_GET_RENDER_STATE)(dev, id, (DWORD)&value);
    if (hr) {
        put(" error");
        result(hr);
    }
    result(value);
}

static void all(void) {
    DWORD i;
    put(" |");
    state(BLEND);
    state(LIGHTING);
    put(" bound ");
    for (i = 0; i < 2; i++) {
        void *got = NULL;
        DWORD hr = SLOT(CALL2, dev, DEVICE8_GET_TEXTURE)(dev, i, (DWORD)&got);
        if (hr) {
            put(" error");
            result(hr);
        } else {
            name(got);
            if (got) {
                SLOT(CALL0, got, TEXTURE8_RELEASE)(got);
            }
        }
    }
    put(" held ");
    name(saved[0]);
    name(saved[1]);
    put(" refs");
    result(d3d8_count(textures[0]));
    result(d3d8_count(textures[1]));
    result(d3d8_count(dev));
    put("\r\n");
}

static void fresh(void) {
    DWORD i, words[PRESENT8_WORDS];
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
    dev = NULL;
    if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev) || !dev) {
        ExitProcess(2);
    }
    for (i = 0; i < 2; i++) {
        textures[i] = NULL;
        if (SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 1, 0, 21, 1, (DWORD)&textures[i]) || !textures[i]) {
            ExitProcess(3);
        }
    }
    token = 0;
    if (SLOT(CALL2, dev, DEVICE8_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&token)) {
        ExitProcess(4);
    }
    live = TRUE;
    put("fresh");
    all();
}

static void drop(void) {
    DWORD i;
    put("end");
    erase();
    for (i = 0; i < 2; i++) {
        release_held(i);
        result(SLOT(CALL2, dev, DEVICE8_SET_TEXTURE)(dev, i, 0));
    }
    for (i = 0; i < 2; i++) {
        result(SLOT(CALL0, textures[i], TEXTURE8_RELEASE)(textures[i]));
    }
    result(SLOT(CALL0, dev, DEVICE8_RELEASE)(dev));
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc = {0};
    begin("d3d8random");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeD3d8random";
    if (!RegisterClassA(&wc)) {
        ExitProcess(1);
    }
    window = CreateWindowExA(0, wc.class_name, "d3d8random", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, wc.instance, NULL);
    d3d = Direct3DCreate8(220);
    if (!window || !d3d) {
        ExitProcess(1);
    }
    play(4);
    d3d_release("d3d.release", d3d);
    DestroyWindow(window);
    finish("d3d8random");
}
