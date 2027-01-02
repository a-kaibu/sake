/* Direct3D 11 で描いて中身を読む、ゲストの共通の道具。 */
#include "d3d11.h"
#include "d3d11draw_shaders.h"

int _fltused;

typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} TEXTURE2;

typedef struct {
    float place[4], first[4], second[4];
} VERTEX;

typedef struct {
    const char *semantic;
    DWORD index, format, slot, offset, kind, step;
} ELEMENT;

typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD sub, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *UPDATE_CALL)(void *context, void *resource, DWORD sub, const void *box, const void *data, DWORD row, DWORD depth);
typedef void(WINAPI *PAIR_CALL)(void *context, void *first, void *second);
typedef void(WINAPI *ONE_CALL)(void *context, void *object);
typedef void(WINAPI *NUMBER_CALL)(void *context, DWORD number);
typedef void(WINAPI *DRAW_CALL)(void *context, DWORD many, DWORD first);
typedef void(WINAPI *INDEXED_CALL)(void *context, DWORD many, DWORD first, LONG base);
typedef void(WINAPI *CLEAR_COLOR)(void *context, void *view, const float *color);
typedef void(WINAPI *CLEAR_DEPTH)(void *context, void *view, DWORD flags, float depth, DWORD stencil);
typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *VERTICES_CALL)(void *context, DWORD first, DWORD many, void **objects, const DWORD *strides, const DWORD *offsets);
typedef void(WINAPI *INDICES_CALL)(void *context, void *object, DWORD format, DWORD offset);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *BLEND_CALL)(void *context, void *state, const float *factor, DWORD mask);
typedef void(WINAPI *DEPTH_CALL)(void *context, void *state, DWORD reference);
typedef void(WINAPI *RECTS_CALL)(void *context, DWORD many, const void *rects);
typedef void(WINAPI *SHADER_CALL)(void *context, void *shader, void **classes, DWORD many);
typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef DWORD(WINAPI *MAKE_LAYOUT)(void *device, const ELEMENT *elements, DWORD many, const void *code, DWORD size, void **out);

#define CTX(type, slot) SLOT(type, context, slot)
#define DEV(type, slot) SLOT(type, device, slot)
#define MANY(list) (sizeof(list) / sizeof((list)[0]))

enum { FLOATS = 0x02, BYTES = 0x1C, SMALL_REAL = 0x29, HALVES = 0x38, FOUR_HALVES = 0x0A, ALPHA = 0x41, DEEP_TEXTURE = 0x13, DEEP = 0x14, DEEP_SHORT = 0x37 };

static VERTEX corners[64];
static void *vertices, *pass, *layout;
static DWORD seed = 1;

static void release(void *object) { SLOT(COUNT, object, RELEASE)(object); }

static void must(const char *name, DWORD answer) {
    if (answer != 0) {
        line(name, answer);
        ExitProcess(1);
    }
}

static inline DWORD next(void) {
    seed = seed * 1103515245u + 12345u;
    return seed >> 8;
}

static inline void *shader(const DWORD *code, DWORD size) {
    void *made = NULL;
    must("shader", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &made));
    return made;
}

static void *buffer(DWORD size, DWORD bind) {
    DWORD desc[6] = {size, USAGE_DEFAULT, bind, 0, 0, 0};
    void *made = NULL;
    must("buffer", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made));
    return made;
}

static void *texture(const TEXTURE2 *desc, const INITIAL *data) {
    void *made = NULL;
    must("texture", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, desc, data, &made));
    return made;
}

static inline void *state(DWORD slot, const void *desc) {
    void *made = NULL;
    must("state", DEV(MAKE, slot)(device, desc, &made));
    return made;
}

static void update(void *resource, const void *data) { CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, resource, 0, NULL, data, 0, 0); }

/* 描く先と、その大きさの範囲を結び付ける。 */
typedef struct {
    TEXTURE2 desc;
    void *memory, *view, *deep, *deep_view;
} TARGET;

static TARGET target_over(DWORD width, DWORD height, DWORD format, DWORD deepness) {
    TARGET made = {{width, height, 1, 1, format, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0}, NULL, NULL, NULL, NULL};
    TEXTURE2 deep = {width, height, 1, 1, deepness, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    float view[6] = {0, 0, (float)width, (float)height, 0, 1};
    made.memory = texture(&made.desc, NULL);
    made.deep = texture(&deep, NULL);
    must("rtv", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made.memory, NULL, &made.view));
    must("dsv", DEV(MAKE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, made.deep, NULL, &made.deep_view));
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &made.view, made.deep_view);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    return made;
}

static inline TARGET target(DWORD width, DWORD height, DWORD format) { return target_over(width, height, format, DEEP); }

static inline void clear(TARGET *into, float red, float green, float blue, float alpha) {
    float color[4] = {red, green, blue, alpha};
    CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into->view, color);
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into->deep_view, 3, 1.0f, 0);
}

static inline void drop(TARGET *gone) {
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    release(gone->view);
    release(gone->deep_view);
    release(gone->memory);
    release(gone->deep);
}

static DWORD pixel_size(DWORD format) {
    if (format >= 1 && format <= 4) {
        return 16;
    }
    if (format >= 5 && format <= 8) {
        return 12;
    }
    if (format == DEEP || (format >= 9 && format <= 18) || format == DEEP_TEXTURE) {
        return 8;
    }
    if (format >= 60 && format <= 65) {
        return 1;
    }
    return (format >= 48 && format <= 59) || format == 85 || format == 86 || format == 115 ? 2 : 4;
}

/* 中身を読む。`raw` なら語を行ごとに、そうでなければ畳んだ値を書く。 */
static void show_memory(const char *name, void *memory, const TEXTURE2 *desc, DWORD raw) {
    TEXTURE2 copy = *desc;
    MAPPED mapped;
    DWORD x, y, hash = 2166136261u, words = desc->width * pixel_size(desc->format) / 4;
    void *read;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, memory);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    put(name);
    for (y = 0; y < desc->height; y++) {
        const DWORD *row = (const DWORD *)((const unsigned char *)mapped.data + y * mapped.row);
        if (raw) {
            put("\r\n ");
        }
        for (x = 0; x < words; x++) {
            hash = (hash ^ row[x]) * 16777619u;
            if (raw) {
                put(" ");
                put_hex(row[x]);
            }
        }
    }
    put_value("hash", hash);
    done();
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, 0);
    release(read);
}

static inline void show(const char *name, TARGET *from, DWORD raw) { show_memory(name, from->memory, &from->desc, raw); }

static inline void use(void *pixel) { CTX(SHADER_CALL, CONTEXT2_PS_SET_SHADER)(context, pixel, NULL, 0); }

static void corner(DWORD at, float x, float y, float z, float w, float u, float v, float s, float t) {
    VERTEX made = {{x, y, z, w}, {u, v, s, t}, {t, s, v, u}};
    corners[at] = made;
}

static void draw(DWORD many) {
    update(vertices, corners);
    CTX(DRAW_CALL, CONTEXT2_DRAW)(context, many, 0);
}

/* 全ての画素を覆う二つの三角形。座標は左上が (u0, v0)、右下が (u1, v1)。 */
static inline void whole(float z, float u0, float v0, float u1, float v1, float s, float t) {
    corner(0, -1, 1, z, 1, u0, v0, s, t);
    corner(1, 1, 1, z, 1, u1, v0, s, t);
    corner(2, -1, -1, z, 1, u0, v1, s, t);
    corner(3, -1, -1, z, 1, u0, v1, s, t);
    corner(4, 1, 1, z, 1, u1, v0, s, t);
    corner(5, 1, -1, z, 1, u1, v1, s, t);
    draw(6);
}

/* 頂点をそのまま渡すシェーダーと、頂点の並びとバッファを結び付ける。 */
static inline void open_paint(void) {
    static const ELEMENT ELEMENTS[] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"TEXCOORD", 0, FLOATS, 0, 16, 0, 0}, {"TEXCOORD", 1, FLOATS, 0, 32, 0, 0}};
    static const DWORD STRIDE = sizeof(VERTEX), START = 0;
    open_device();
    must("vertex", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, VS_PASS, sizeof VS_PASS, NULL, &pass));
    must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 3, VS_PASS, sizeof VS_PASS, &layout));
    vertices = buffer(sizeof corners, BIND_VB);
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, layout);
    CTX(VERTICES_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, &vertices, &STRIDE, &START);
    CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 4);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, pass, NULL, 0);
}
