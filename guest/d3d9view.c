/*
 * Direct3D 9 の視野と描く先の細かい規則の縦断シナリオ (d3d9)。体験版 e155 (NeXAS) の使う方法の、d3d9frame.c の測らない組を測る:
 * 描く先からはみ出す視野、視野の中だけの Clear、段の数 0 の描く先のテクスチャ、参照の無くなった描く先、テクスチャの段からと段への StretchRect、
 * 場面の外の描画、使えるテクスチャのメモリの量、描く窓を渡さない装置。
 */
#include "d3d9target.h"

static void *back;

static void digest_target(const char *name) {
    DWORD pitch, x, y;
    DWORD hash = 0x811C9DC5u;
    BYTE *bits = read_target(&pitch);
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            hash = (hash ^ word_at(bits, pitch, x, y)) * 0x01000193u;
        }
    }
    close_target();
    line(name, hash);
}

static void viewport(const char *name) {
    DWORD words[6];
    DWORD hr;
    d3d_fill(words, 6, 0xCCCCCCCCu);
    hr = SLOT(CALL1, dev, DEVICE9_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words(name, hr, words, 6);
}

/* 視野を据えて読み、全体を塗る Clear と、描いた矩形の要約を書く。 */
static void view(const char *name, const DWORD words[6]) {
    static const float place[4] = {3.5f, 2.5f, 59.5f, 45.5f};
    static const float tex[4] = {0, 0, 1, 1};
    static const DWORD whole[6] = {0, 0, 64, 48, 0, 0x3F800000u};
    static const RECT rects[2] = {{-5, -5, 20, 20}, {30, 10, 90, 90}};
    put(name);
    put("\r\n");
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)whole);
    clear_target(0xFF204060u);
    line("view.set", SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)words));
    viewport("view.get");
    line("view.clear", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x7F102030u, 0x3F800000u, 0));
    digest_target("view.clear.digest");
    line("view.rects", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 2, (DWORD)rects, 1, 0x11405060u, 0x3F800000u, 0));
    digest_target("view.rects.digest");
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("view.draw", draw_quad(place, tex, 0xFF90A0B0u));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    digest_target("view.draw.digest");
}

/* 手前と奥の深度の組の読み返し。 */
static void depths(void) {
    static const DWORD PAIRS[][2] = {
        {0, 0}, {0x3F000000u, 0x3F000000u}, {0x3F000000u, 0x3F000001u}, {0x3F000000u, 0x3F002000u}, {0x3F7FF972u, 0x3E4CCCCDu},
        {0x3F7FBE77u, 0x3F7FBE77u}, {0xBF800000u, 0x40000000u}, {0x40000000u, 0x40400000u}, {0x40000000u, 0x3F800000u}, {0xC0000000u, 0xBF800000u},
        {0xBF800000u, 0xBF800000u}, {0x3F800000u, 0}, {0x3DCCCCCDu, 0}, {0x3E99999Au, 0x3E99999Au},
        {0x3EFFFFFFu, 0x3EFFFFFFu}, {0x3ECCCCCDu, 0x3ECCCCCDu}, {0, 0x3A83126Fu}, {0, 0x3A81C2E3u},
    };
    DWORD i;
    for (i = 0; i < sizeof(PAIRS) / sizeof(PAIRS[0]); i++) {
        DWORD words[6] = {1, 2, 3, 4, 0, 0};
        words[4] = PAIRS[i][0];
        words[5] = PAIRS[i][1];
        SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)words);
        viewport("view.pair");
    }
}

/* 場面の外で描けるのはどんなときか。 */
static void drawn(const char *name, DWORD color) {
    static const float place[4] = {3.5f, 2.5f, 59.5f, 45.5f};
    static const float tex[4] = {0, 0, 1, 1};
    clear_target(0xFF204060u);
    line(name, draw_quad(place, tex, color));
    digest_target("scene.digest");
}

static void scenes(void) {
    void *stream = NULL;
    DWORD offset, stride;
    drawn("scene.never", 0xFF010101u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    drawn("scene.empty", 0xFF020202u);
    line("scene.present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    drawn("scene.presented", 0xFF030303u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    drawn("scene.inside", 0xFF040404u);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    drawn("scene.outside", 0xFF050505u);
    line("scene.present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    drawn("scene.presented", 0xFF060606u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("scene.present.inside", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    drawn("scene.presented.inside", 0xFF070707u);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line("stream.up.zero", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 0, (DWORD)&stream, 28));
    SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, 0, (DWORD)&stream, (DWORD)&offset, (DWORD)&stride);
    line("stream.up.null", (DWORD)(stream == NULL));
    if (stream != NULL) {
        line("stream.up.release", SLOT(CALL0, stream, VERTEXBUFFER9_RELEASE)(stream));
    }
}

static void views(void) {
    static const DWORD INSIDE[6] = {10, 5, 30, 20, 0, 0x3F800000u};
    static const DWORD LAST[6] = {63, 47, 1, 1, 0, 0x3F800000u};
    static const DWORD PAST[6] = {40, 30, 64, 48, 0, 0x3F800000u};
    static const DWORD OUTSIDE[6] = {100, 100, 10, 10, 0, 0x3F800000u};
    static const DWORD EMPTY[6] = {10, 10, 0, 0, 0, 0x3F800000u};
    static const DWORD WIDE[6] = {0, 0, 65, 48, 0, 0x3F800000u};
    static const DWORD DEPTH[6] = {10, 5, 30, 20, 0x3F000000u, 0x3E800000u};
    static const DWORD FLAT[6] = {10, 5, 30, 20, 0x3F800000u, 0x3F800000u};
    static const DWORD TURNED[6] = {0xFFFFFFF0u, 5, 40, 20, 0, 0x3F800000u};
    static const DWORD WHOLE[6] = {0, 0, 64, 48, 0, 0x3F800000u};
    view("inside", INSIDE);
    view("last", LAST);
    view("past", PAST);
    view("outside", OUTSIDE);
    view("empty", EMPTY);
    view("wide", WIDE);
    view("depth", DEPTH);
    view("flat", FLAT);
    view("turned", TURNED);
    depths();
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)WHOLE);
}

/* 段の数 0 の描く先のテクスチャの形と、小さい段を描く先にしたときの視野。 */
static void chains(void) {
    void *texture = NULL;
    void *level = NULL;
    DWORD words[8];
    DWORD i;
    line("chain", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 2048, 1024, 0, 1, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&texture, 0));
    line("chain.levels", SLOT(CALL0, texture, TEXTURE9_GET_LEVEL_COUNT)(texture));
    for (i = 0; i < 12; i += 5) {
        d3d_fill(words, 8, 0xCCCCCCCCu);
        d3d_words("chain.desc", SLOT(CALL2, texture, TEXTURE9_GET_LEVEL_DESC)(texture, i, (DWORD)words), words, 8);
    }
    line("chain.level", SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 3, (DWORD)&level));
    line("chain.target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)level));
    viewport("chain.view");
    d3d_release("chain.level.release", level);
    d3d_release("chain.release", texture);
    texture = NULL;
    line("chain.bound", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&level));
    line("chain.bound.same", (DWORD)(level != NULL));
    d3d_release("chain.bound.release", level);
    line("chain.lock", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)back));
    line("chain.managed", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 64, 64, 1, 1, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&texture, 0));
    line("chain.memory", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 64, 64, 1, 1, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&texture, 0));
    line("chain.dynamic", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 64, 64, 1, 0x201, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&texture, 0));
}

static DWORD stretch(void *from, const RECT *source, void *to, const RECT *place, DWORD filter) {
    return SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)from, (DWORD)source, (DWORD)to, (DWORD)place, filter);
}

/* 参照の無くなった描く先、場面の中での描く先の替え、テクスチャの段からと段への写し。 */
static void targets(void) {
    static const RECT part = {4, 5, 34, 25};
    static const RECT moved = {20, 15, 50, 35};
    static const RECT past = {40, 15, 70, 35};
    static const RECT turned = {50, 15, 20, 35};
    static const RECT empty = {20, 15, 20, 35};
    static const RECT negative = {-10, 15, 20, 35};
    static const RECT corner_part = {0, 0, 4, 4};
    static const RECT other_corner = {40, 40, 44, 44};
    void *frame = NULL;
    void *texture = texture_of(64, 48, 1, D3DFMT_X8R8G8B8, DEFAULT);
    void *plain = texture_of(64, 48, 0, D3DFMT_X8R8G8B8, DEFAULT);
    void *level = NULL;
    void *plain_level = NULL;
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&level);
    SLOT(CALL2, plain, TEXTURE9_GET_SURFACE_LEVEL)(plain, 0, (DWORD)&plain_level);
    line("frame", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 64, 48, D3DFMT_X8R8G8B8, 0, 0, 0, (DWORD)&frame, 0));
    line("frame.dev", count_of(dev));
    line("frame.bind", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame));
    line("frame.lock", SLOT(CALL3, frame, SURFACE9_LOCK_RECT)(frame, (DWORD)locked, 0, 0));
    line("frame.lock.pitch", locked[0]);
    clear_target(0xFF123456u);
    target = frame;
    digest_target("frame.digest");
    line("frame.to.level", stretch(frame, &part, level, &moved, 1));
    line("frame.to.plain", stretch(frame, &part, plain_level, &moved, 1));
    line("level.to.back", stretch(level, NULL, back, NULL, 0));
    line("plain.to.back", stretch(plain_level, NULL, back, NULL, 0));
    target = back;
    digest_target("level.digest");
    line("place.past", stretch(level, &part, back, &past, 1));
    line("place.turned", stretch(level, &part, back, &turned, 1));
    line("place.empty", stretch(level, &part, back, &empty, 1));
    line("place.negative", stretch(level, &part, back, &negative, 1));
    line("place.filter", stretch(level, &part, back, &moved, 4));
    line("place.same", stretch(level, &part, level, &part, 1));
    line("place.apart", stretch(level, &corner_part, level, &other_corner, 1));
    digest_target("place.digest");
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("scene.bind", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)level));
    line("scene.again", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    d3d_release("frame.release", frame);
    line("frame.gone.dev", count_of(dev));
    clear_target(0xFF654321u);
    frame = NULL;
    line("frame.bound", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&frame));
    line("frame.bound.refs", count_of(frame));
    line("frame.bound.copy", stretch(frame, NULL, back, NULL, 0));
    digest_target("frame.bound.digest");
    d3d_release("frame.bound.release", frame);
    line("frame.unbind", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)back));
    d3d_release("plain.level.release", plain_level);
    d3d_release("plain.release", plain);
    d3d_release("level.release", level);
    d3d_release("texture.release", texture);
}

/* 使えるテクスチャのメモリの量が、作った資源の大きさと置き場所でどう減るか。 */
static void room(const char *name) {
    line(name, SLOT(CALL0, dev, DEVICE9_GET_AVAILABLE_TEXTURE_MEM)(dev));
}

static void rooms(void) {
    static const DWORD SIZES[] = {256, 512, 512, 512, 1024, 768, 4096, 4096};
    void *made[8];
    void *other;
    DWORD i;
    room("room.first");
    for (i = 0; i < 8; i++) {
        made[i] = texture_of(SIZES[i], SIZES[i], 1, D3DFMT_A8R8G8B8, DEFAULT);
        room("room.target");
    }
    other = texture_of(2048, 2048, 0, D3DFMT_A8R8G8B8, DEFAULT);
    room("room.plain");
    d3d_release("room.plain.release", other);
    room("room.plain.gone");
    other = texture_of(2048, 2048, 0x200, D3DFMT_A8R8G8B8, DEFAULT);
    room("room.dynamic");
    d3d_release("room.dynamic.release", other);
    other = texture_of(2048, 2048, 0, D3DFMT_A8R8G8B8, MANAGED);
    room("room.managed");
    d3d_release("room.managed.release", other);
    other = texture_of(2048, 2048, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    room("room.system");
    d3d_release("room.system.release", other);
    SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 2048, 2048, 0, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&other, 0);
    room("room.chain");
    d3d_release("room.chain.release", other);
    SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 0x1000000u, 8, CORNER_FVF, DEFAULT, (DWORD)&other, 0);
    room("room.vertices");
    d3d_release("room.vertices.release", other);
    for (i = 0; i < 8; i++) {
        d3d_release("room.release", made[i]);
        room("room.back");
    }
}

/* 描く窓を渡さない D3DPRESENT_PARAMETERS は、書き戻した窓が何か。 */
static void windows(void) {
    DWORD words[14];
    void *second = NULL;
    d3d_fill(words, 14, 0);
    words[2] = D3DFMT_X8R8G8B8;
    words[6] = 1;
    words[8] = 1;
    line("second", SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x24, (DWORD)words, (DWORD)&second));
    line("second.window.null", (DWORD)(words[7] == 0));
    line("second.window.same", (DWORD)(words[7] == (DWORD)window));
    line("second.width", words[0]);
    line("second.present", SLOT(CALL4, second, DEVICE9_PRESENT)(second, 0, 0, 0, 0));
    line("second.present.window", SLOT(CALL4, second, DEVICE9_PRESENT)(second, 0, 0, (DWORD)window, 0));
    d3d_release("second.release", second);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9view: start\r\n");
    open_device(64, 48);
    back = target;
    render_state(0x16, 1);
    scenes();
    views();
    chains();
    targets();
    rooms();
    windows();
    close_device();
    put("d3d9view: end\r\n");
    ExitProcess(42);
}
