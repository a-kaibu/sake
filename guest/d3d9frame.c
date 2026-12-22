/*
 * Direct3D 9 の一枚の画面の縦断シナリオ (d3d9)。体験版 e155 (NeXAS) の順で、描く先にできるテクスチャと CreateRenderTarget の面を作り、
 * FVF 0x1C4 (XYZRHW・DIFFUSE・SPECULAR・TEX1、32 バイト) の三角形ストリップ 2 枚を DrawPrimitiveUP で描き、StretchRect で裏の面へ写す。
 *
 * 答え・参照の数・視野・描いた後の頂点の出どころ・状態の既定値と、面の画素の FNV-1a を書く。番地は書かず、同じかだけを書く。
 */
#include "d3d9target.h"

#define TRIAL_FVF 0x1C4u

typedef struct {
    float x, y, z, rhw;
    DWORD color, specular;
    float u, v;
} VERTEX;

static void *frame;
static void *back;

/* 全ての画素の FNV-1a と、間を空けた 8 画素。 */
static void digest_of(void *surface, DWORD cx, DWORD cy) {
    DWORD locked[2] = {0, 0};
    DWORD some[8];
    DWORD hash = 0x811C9DC5u;
    DWORD x, y;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)memory);
    if (hr != 0 || SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10) != 0) {
        line("  unread", hr);
        return;
    }
    for (y = 0; y < cy; y++) {
        for (x = 0; x < cx; x++) {
            hash = (hash ^ (word_at((const BYTE *)locked[1], locked[0], x, y) & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    for (x = 0; x < 8; x++) {
        some[x] = word_at((const BYTE *)locked[1], locked[0], 40 + 97 * x, 30 + 73 * x) & 0xFFFFFFu;
    }
    close_target();
    d3d_words("  digest", hash, some, 8);
}

static void viewport(const char *name) {
    DWORD words[6];
    DWORD hr;
    d3d_fill(words, 6, 0xCCCCCCCCu);
    hr = SLOT(CALL1, dev, DEVICE9_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words(name, hr, words, 6);
}

static void desc(const char *name, void *surface) {
    DWORD words[8];
    DWORD hr;
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, surface, SURFACE9_GET_DESC)(surface, (DWORD)words);
    d3d_words(name, hr, words, 8);
}

/* 体験版と同じ矩形: 位置は画素の角から 0.5 引き、テクスチャの座標は等倍。 */
static DWORD quad(DWORD x, DWORD y, DWORD cx, DWORD cy, DWORD size, DWORD color, DWORD specular) {
    VERTEX list[4];
    DWORD i;
    for (i = 0; i < 4; i++) {
        DWORD right = i & 1u, low = i >> 1;
        list[i].x = (float)(x + right * cx) - 0.5f;
        list[i].y = (float)(y + low * cy) - 0.5f;
        list[i].z = 0;
        list[i].rhw = 1;
        list[i].color = color;
        list[i].specular = specular;
        list[i].u = (float)(right * cx) / (float)size;
        list[i].v = (float)(low * cy) / (float)size;
    }
    return SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 2, (DWORD)list, sizeof(VERTEX));
}

static void state_of(const char *name, DWORD method, DWORD a, DWORD b) {
    DWORD word = 0xCCCCCCCCu;
    DWORD hr = method == DEVICE9_GET_RENDER_STATE ? SLOT(CALL2, dev, method)(dev, a, (DWORD)&word) : SLOT(CALL3, dev, method)(dev, a, b, (DWORD)&word);
    d3d_words(name, hr, &word, 1);
}

static void open_trial(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = { 0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d9frame" };
    DWORD words[14];
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9frame", "d3d9", 0x80000000u, 0, 0, 800, 600, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate9(32);
    d3d_fill(words, 14, 0);
    words[2] = D3DFMT_X8R8G8B8;
    words[6] = 1;
    words[8] = 1;
    words[11] = 1;
    words[13] = 0x80000000u;
    d3d_words("device", SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x24, (DWORD)words, (DWORD)&dev), words, 7);
    if (dev == NULL) {
        ExitProcess(1);
    }
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 800, 600, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
    SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back);
}

static void *picture(void) {
    void *made = texture_of(1024, 1024, 0, D3DFMT_A8R8G8B8, MANAGED);
    DWORD pitch, x, y;
    BYTE *bits = lock_level(made, 0, &pitch);
    for (y = 0; y < 1024; y++) {
        for (x = 0; x < 1024; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = noise(x, y);
        }
    }
    unlock_level(made);
    return made;
}

/* 描く先を替えたときの視野と参照の数。 */
static void targets(void) {
    static const DWORD small[6] = {16, 8, 100, 50, 0, 0x3F800000u};
    void *texture = texture_of(1024, 1024, 1, D3DFMT_A8R8G8B8, DEFAULT);
    void *level = NULL;
    void *lost = (void *)0xCCCCCCCCu;
    void *plain = texture_of(64, 64, 0, D3DFMT_A8R8G8B8, DEFAULT);
    void *plain_level = NULL;
    line("level", SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&level));
    desc("level.desc", level);
    line("level.refs", count_of(level));
    viewport("view.first");
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)small);
    viewport("view.small");
    line("target.texture", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)level));
    viewport("view.texture");
    line("level.refs.bound", count_of(level));
    line("clear.texture", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0, 0x3F800000u, 0));
    line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 800, 600, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
    desc("rendertarget.desc", frame);
    line("rendertarget.refs", count_of(frame));
    line("target.frame", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame));
    viewport("view.frame");
    line("target.same", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame));
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)small);
    line("target.again", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame));
    viewport("view.again");
    line("target.null", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, 0));
    line("target.index", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 9, (DWORD)frame));
    SLOT(CALL2, plain, TEXTURE9_GET_SURFACE_LEVEL)(plain, 0, (DWORD)&plain_level);
    line("target.plain", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)plain_level));
    line("rendertarget.zero", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 0, 600, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&lost, 0));
    line("rendertarget.zero.out", (DWORD)(lost == NULL));
    line("memory.multiple", SLOT(CALL0, dev, DEVICE9_GET_AVAILABLE_TEXTURE_MEM)(dev) & 0xFFFFFu);
    d3d_release("plain.level", plain_level);
    d3d_release("plain", plain);
    d3d_release("level", level);
    d3d_release("texture", texture);
}

static void states(void) {
    static const DWORD RENDER[] = {0x07, 0x09, 0x0E, 0x0F, 0x13, 0x14, 0x16, 0x1B, 0x1C, 0x1D, 0x89, 0xA8, 0xAB, 0xCE, 0xCF, 0xD0};
    static const DWORD SAMPLER[] = {1, 2, 5, 6, 7, 11};
    DWORD i;
    for (i = 0; i < sizeof(RENDER) / sizeof(RENDER[0]); i++) {
        line("render.state", RENDER[i]);
        state_of("render.default", DEVICE9_GET_RENDER_STATE, RENDER[i], 0);
    }
    for (i = 1; i <= 6; i++) {
        state_of("stage0.default", DEVICE9_GET_TEXTURE_STAGE_STATE, 0, i);
        state_of("stage1.default", DEVICE9_GET_TEXTURE_STAGE_STATE, 1, i);
    }
    for (i = 0; i < sizeof(SAMPLER) / sizeof(SAMPLER[0]); i++) {
        state_of("sampler.default", DEVICE9_GET_SAMPLER_STATE, 0, SAMPLER[i]);
    }
}

static void begin_frame(void) {
    static const DWORD whole[6] = {0, 0, 800, 600, 0, 0x3F800000u};
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)whole);
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
}

static void drawn(const char *name, DWORD hr) {
    line(name, hr);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    digest_of(frame, 800, 600);
}

static void draws(void) {
    static const DWORD view[6] = {30, 20, 200, 100, 0, 0x3F800000u};
    void *texture = picture();
    void *stream = (void *)0xCCCCCCCCu;
    DWORD offset = 0xCCCCCCCCu, stride = 0xCCCCCCCCu;
    line("fvf", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF));
    render_state(0x16, 1);
    render_state(0x1D, 1);
    sampler_state(5, 2);
    sampler_state(6, 2);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    render_state(0x1B, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    stage_state(0, 4, 2);
    stage_state(0, 5, 2);
    begin_frame();
    drawn("draw.trial", quad(0, 0, 800, 600, 1024, 0xFFFFFFFFu, 0xFF000000u));
    begin_frame();
    drawn("draw.gray", quad(0, 0, 800, 600, 1024, 0xFF808080u, 0xFF000000u));
    begin_frame();
    drawn("draw.specular", quad(0, 0, 800, 600, 1024, 0xFF808080u, 0x00102030u));
    render_state(0x1D, 0);
    begin_frame();
    drawn("draw.specular.off", quad(0, 0, 800, 600, 1024, 0xFF808080u, 0x00102030u));
    render_state(0x1D, 1);
    render_state(0x14, 2);
    begin_frame();
    drawn("draw.add", quad(580, 515, 220, 85, 1024, 0xFFFFFFFFu, 0xFF000000u));
    render_state(0x14, 6);
    begin_frame();
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)view);
    drawn("draw.view", quad(0, 0, 800, 600, 1024, 0xFFFFFFFFu, 0xFF000000u));
    line("stream", SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, 0, (DWORD)&stream, (DWORD)&offset, (DWORD)&stride));
    line("stream.null", (DWORD)(stream == NULL));
    line("stream.offset", offset);
    line("stream.stride", stride);
    line("up.zero", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 0, (DWORD)view, 32));
    line("up.kind", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 7, 2, (DWORD)view, 32));
    line("up.outside", quad(0, 0, 16, 16, 1024, 0xFFFFFFFFu, 0xFF000000u));
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    d3d_release("picture", texture);
}

static DWORD stretch(void *from, const RECT *source, void *to, const RECT *place, DWORD filter) {
    return SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)from, (DWORD)source, (DWORD)to, (DWORD)place, filter);
}

static void copies(void) {
    static const RECT whole = {0, 0, 800, 600};
    static const RECT part = {10, 20, 110, 70};
    static const RECT moved = {300, 200, 400, 250};
    static const RECT past = {0, 0, 801, 600};
    static const RECT turned = {110, 20, 10, 70};
    static const RECT empty = {10, 20, 10, 70};
    line("stretch.trial", stretch(frame, &whole, back, &whole, 2));
    digest_of(back, 800, 600);
    line("stretch.part", stretch(frame, &part, back, &moved, 2));
    digest_of(back, 800, 600);
    line("stretch.null", stretch(frame, NULL, back, NULL, 0));
    digest_of(back, 800, 600);
    line("stretch.past", stretch(frame, &past, back, &whole, 2));
    line("stretch.turned", stretch(frame, &turned, back, &moved, 2));
    line("stretch.empty", stretch(frame, &empty, back, &moved, 2));
    line("stretch.same", stretch(frame, &part, frame, &moved, 2));
    line("stretch.filter", stretch(frame, &whole, back, &whole, 3));
    line("stretch.memory", stretch(memory, &whole, back, &whole, 2));
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("stretch.scene", stretch(frame, &whole, back, &whole, 2));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line("back.refs", count_of(back));
    line("present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9frame: start\r\n");
    open_trial();
    states();
    targets();
    draws();
    copies();
    d3d_release("back", back);
    d3d_release("frame", frame);
    d3d_release("memory", memory);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9frame: end\r\n");
    ExitProcess(42);
}
