/*
 * ID3DXSprite (D3DXCreateSprite) が装置に何を呼ぶか。
 *
 * 装置、状態ブロック、頂点とインデックスのバッファ、テクスチャは手で作った表で、呼ばれた方法の名前と引数を順に書く。
 * 値を返す方法には決まった値を書き、ロックしたバッファは解くときに中身を書く。能力の値を二組にして同じ呼び方を繰り返す。
 */
#include "out.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI D3DXCreateSprite(void *device, void **sprite);

static DWORD page;
static DWORD called_device(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_block(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_vertices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_indices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_texture(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);

static DWORD called_factory(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_surface(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_other(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);

#include "d3dxsprite_device.h"

/* 偽の物。表の番地を初めに持つ。 */
typedef struct {
    void **table;
    DWORD number;
} Object;

typedef struct {
    void **table;
    DWORD number;
    DWORD bytes;
    DWORD offset;
    DWORD locked;
    unsigned char data[0x80000];
} Buffer;

typedef struct {
    void **table;
    DWORD number;
    DWORD width;
    DWORD height;
} Texture;

#define BUFFERS 2
static Object device = {device_table, 0};
static Object blocks[8];
static DWORD block_made;
static DWORD quiet;
static Object factory = {factory_table, 0};
static Object target = {surface_table, 0};
static Object declaration = {other_table, 1};
static Object shader = {other_table, 2};
static Object query = {other_table, 3};
static Buffer vertex_buffers[BUFFERS];
static Buffer index_buffers[BUFFERS];
static Texture textures[2] = {{texture_table, 1, 64, 32}, {texture_table, 2, 100, 50}};
static DWORD vertex_made;
static DWORD index_made;

/* 引数の番地が偽の物なら、その名前。 */
static const char *object_name(DWORD value) {
    if (value == 0) {
        return "0";
    }
    if (value == (DWORD)&textures[0]) {
        return "t1";
    }
    if (value == (DWORD)&textures[1]) {
        return "t2";
    }
    if (value == (DWORD)&vertex_buffers[0]) {
        return "vb0";
    }
    if (value == (DWORD)&vertex_buffers[1]) {
        return "vb1";
    }
    if (value == (DWORD)&index_buffers[0]) {
        return "ib0";
    }
    if (value == (DWORD)&index_buffers[1]) {
        return "ib1";
    }
    if (value == (DWORD)&target) {
        return "target";
    }
    if (value == (DWORD)&declaration) {
        return "declaration";
    }
    if (value == (DWORD)&shader) {
        return "shader";
    }
    return "p";
}

static void traced(const char *prefix, DWORD number, const char *name, const char *kinds, const DWORD *a) {
    DWORD i;
    if (quiet) {
        return;
    }
    put("  ");
    put(prefix);
    if (number != 0) {
        put_hex(number);
        put(" ");
    }
    put(name);
    for (i = 0; kinds[i] != 0; i++) {
        put(" ");
        if (kinds[i] == 'v') {
            put_hex(a[i]);
        } else {
            put(object_name(a[i]));
        }
    }
    put("\r\n");
}

static void words(const char *name, const DWORD *data, DWORD count) {
    DWORD i;
    put("    ");
    put(name);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n     " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void fill(void *to, DWORD value, DWORD count) {
    volatile DWORD *at = to;
    DWORD i;
    for (i = 0; i < count; i++) {
        at[i] = value;
    }
}

static void matrix(DWORD *to, DWORD first) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        to[i] = first + (i << 16);
    }
}

static void caps(DWORD *to) {
    fill(to, page == 0 ? 0 : 0xFFFFFFFFu, 76);
    if (page == 0) {
        return;
    }
    to[0] = 1;
    to[1] = 0;
    to[22] = 4096;
    to[23] = 4096;
    to[27] = 16;
    to[37] = 8;
    to[38] = 8;
    to[40] = 8;
    to[47] = 16;
    to[49] = 0xFFFE0300u;
    to[51] = 0xFFFF0300u;
}

static Object *new_block(void) {
    Object *made = &blocks[block_made % 8];
    made->table = block_table;
    made->number = ++block_made;
    put("    made block ");
    put_hex(made->number);
    put("\r\n");
    return made;
}

static DWORD called_device(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    DWORD *to;
    (void)self;
    traced("", 0, name, kinds, a);
    switch (slot) {
    case 1:
        return 2;
    case 2:
        return 1;
    case 6: /* GetDirect3D */
        *(void **)a[0] = &factory;
        break;
    case 18: /* GetBackBuffer */
        *(void **)a[3] = &target;
        break;
    case 23: /* CreateTexture */
        *(void **)a[6] = &textures[0];
        break;
    case 38: /* GetRenderTarget */
        *(void **)a[1] = &target;
        break;
    case 40: /* GetDepthStencilSurface */
        *(void **)a[0] = NULL;
        return 0x88760866u;
    case 86: { /* CreateVertexDeclaration */
        const unsigned short *element = (const unsigned short *)a[0];
        DWORD count = 0;
        while (count < 16 && element[4 * count] != 0xFF) {
            count++;
        }
        words("elements", (const DWORD *)a[0], 2 * count);
        *(void **)a[1] = &declaration;
        break;
    }
    case 91: /* CreateVertexShader */
    case 106: /* CreatePixelShader */
        *(void **)a[1] = &shader;
        break;
    case 118: /* CreateQuery */
        if (a[1] != 0) {
            *(void **)a[1] = &query;
        }
        break;
    case 7: /* GetDeviceCaps */
        caps((DWORD *)a[0]);
        break;
    case 8: /* GetDisplayMode */
        to = (DWORD *)a[1];
        to[0] = 640;
        to[1] = 480;
        to[2] = 60;
        to[3] = 22;
        break;
    case 9: /* GetCreationParameters */
        to = (DWORD *)a[0];
        to[0] = 0;
        to[1] = 1;
        to[2] = 0;
        to[3] = 0x40;
        break;
    case 26: /* CreateVertexBuffer */
    case 27: /* CreateIndexBuffer */ {
        Buffer *made;
        DWORD *count = slot == 26 ? &vertex_made : &index_made;
        if (a[0] > sizeof vertex_buffers[0].data) {
            return 0x8007000Eu;
        }
        made = slot == 26 ? &vertex_buffers[*count % BUFFERS] : &index_buffers[*count % BUFFERS];
        made->table = slot == 26 ? vertices_table : indices_table;
        made->number = 1 + *count % BUFFERS;
        made->bytes = a[0];
        (*count)++;
        *(void **)a[4] = made;
        break;
    }
    case 44: /* SetTransform */
        words("matrix", (const DWORD *)a[1], 16);
        break;
    case 82: { /* DrawIndexedPrimitive(type, base, first, vertices, start, count) */
        DWORD from = (a[1] + a[2]) * 6, size = a[3] * 6;
        words("drawn", (const DWORD *)vertex_buffers[0].data + from, quiet ? 6 : size < 144 ? size : 144);
        break;
    }
    case 45: /* GetTransform */
        matrix((DWORD *)a[1], 0x3F000000u);
        break;
    case 48: /* GetViewport */
        to = (DWORD *)a[0];
        to[0] = 16;
        to[1] = 8;
        to[2] = 640;
        to[3] = 480;
        to[4] = 0;
        to[5] = 0x3F800000u;
        break;
    case 50: /* GetMaterial */
        fill((void *)a[0], 0, 17);
        break;
    case 58: /* GetRenderState */
        *(DWORD *)a[1] = 0xA000 + a[0];
        break;
    case 59: /* CreateStateBlock */
        *(void **)a[1] = new_block();
        break;
    case 61: /* EndStateBlock */
        *(void **)a[0] = new_block();
        break;
    case 64: /* GetTexture */
        *(DWORD *)a[1] = 0;
        break;
    case 66: /* GetTextureStageState */
        *(DWORD *)a[2] = 0xB000 + a[1];
        break;
    case 68: /* GetSamplerState */
        *(DWORD *)a[2] = 0xC000 + a[1];
        break;
    case 78: /* GetSoftwareVertexProcessing */
    case 80: /* GetNPatchMode */
        return 0;
    case 88: /* GetVertexDeclaration */
    case 93: /* GetVertexShader */
    case 105: /* GetIndices */
    case 108: /* GetPixelShader */
        *(DWORD *)a[0] = 0;
        break;
    case 90: /* GetFVF */
        *(DWORD *)a[0] = 0x1C4;
        break;
    case 101: /* GetStreamSource */
        *(DWORD *)a[1] = 0;
        *(DWORD *)a[2] = 0;
        *(DWORD *)a[3] = 0;
        break;
    case 83: /* DrawPrimitiveUP */
        words("vertices", (const DWORD *)a[2], a[3] < 512 ? (a[1] * 3 * a[3] / 4 < 96 ? a[1] * 3 * a[3] / 4 : 96) : 0);
        break;
    default:
        break;
    }
    return 0;
}

/* AddRef は 2、Release は 1、ほかは成功。 */
static DWORD counted(DWORD slot) {
    return slot == 1 ? 2 : slot == 2 ? 1 : 0;
}

static DWORD called_block(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    traced("block ", ((const Object *)self)->number, name, kinds, a);
    return counted(slot);
}

static DWORD called_buffer(Buffer *buffer, const char *prefix, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    traced(prefix, buffer->number, name, kinds, a);
    if (slot == 11) { /* Lock(offset, size, data, flags) */
        buffer->offset = a[0] < buffer->bytes ? a[0] : 0;
        buffer->locked = a[1] != 0 && a[1] <= buffer->bytes - buffer->offset ? a[1] : buffer->bytes - buffer->offset;
        *(void **)a[2] = buffer->data + buffer->offset;
    }
    if (slot == 12 && buffer->table == indices_table) { /* Unlock */
        words("written", (const DWORD *)(buffer->data + buffer->offset), 48);
    }
    return counted(slot);
}

static DWORD called_vertices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    return called_buffer(self, "vertices ", slot, name, kinds, a);
}

static DWORD called_indices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    return called_buffer(self, "indices ", slot, name, kinds, a);
}

static DWORD called_texture(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    const Texture *texture = self;
    traced("texture ", texture->number, name, kinds, a);
    if (slot == 17) { /* GetLevelDesc(level, desc) */
        DWORD *to = (DWORD *)a[1];
        to[0] = 21;
        to[1] = 1;
        to[2] = 0;
        to[3] = 1;
        to[4] = 0;
        to[5] = 0;
        to[6] = texture->width;
        to[7] = texture->height;
    }
    if (slot == 13) { /* GetLevelCount */
        return 1;
    }
    if (slot == 10) { /* GetType */
        return 3;
    }
    return counted(slot);
}

static DWORD called_factory(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    (void)self;
    traced("factory ", 0, name, kinds, a);
    if (slot == 8) { /* GetAdapterDisplayMode(adapter, mode) */
        DWORD *to = (DWORD *)a[1];
        to[0] = 640;
        to[1] = 480;
        to[2] = 60;
        to[3] = 22;
    }
    if (slot == 14) { /* GetDeviceCaps(adapter, type, caps) */
        caps((DWORD *)a[2]);
    }
    return counted(slot);
}

static DWORD called_surface(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    (void)self;
    traced("surface ", 0, name, kinds, a);
    if (slot == 12) { /* GetDesc */
        DWORD *to = (DWORD *)a[0];
        to[0] = 22;
        to[1] = 1;
        to[2] = 1;
        to[3] = 0;
        to[4] = 0;
        to[5] = 0;
        to[6] = 640;
        to[7] = 480;
    }
    return counted(slot);
}

static DWORD called_other(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    const Object *object = self;
    traced("object ", object->number, name, kinds, a);
    return counted(slot);
}

#define METHOD(object, slot, type) ((type)(*(void ***)(object))[slot])

typedef DWORD(WINAPI *PLAIN)(void *);
typedef HRESULT(WINAPI *WITH)(void *, const void *);
typedef HRESULT(WINAPI *OUT_OF)(void *, void *);
typedef HRESULT(WINAPI *WORLD)(void *, const void *, const void *);
typedef HRESULT(WINAPI *FLAGS)(void *, DWORD);
typedef HRESULT(WINAPI *DRAW)(void *, void *, const void *, const void *, const void *, DWORD);

static void *sprite;

static void said(const char *what, HRESULT hr) {
    put(what);
    put(" = ");
    put_hex((DWORD)hr);
    put("\r\n");
}

static void begin(DWORD flags) {
    put("Begin ");
    put_hex(flags);
    put("\r\n");
    said("Begin", METHOD(sprite, 8, FLAGS)(sprite, flags));
}

static void draw(void *texture, const DWORD *rect, const DWORD *center, const DWORD *position, DWORD color) {
    said("Draw", METHOD(sprite, 9, DRAW)(sprite, texture, rect, center, position, color));
}

static void plain(const char *what, DWORD slot) {
    said(what, (HRESULT)METHOD(sprite, slot, PLAIN)(sprite));
}

/* 浮動小数の 32 ビットの形。 */
#define F0 0u
#define F1 0x3F800000u
#define F2 0x40000000u
#define F4 0x40800000u
#define F5 0x40A00000u
#define F10 0x41200000u
#define F20 0x41A00000u
#define F100 0x42C80000u
#define HALF 0x3F000000u
#define QUARTER 0x3E800000u

static const DWORD rect[4] = {1, 2, 33, 18};
static const DWORD center[3] = {F4, F5, F0};
static const DWORD position[3] = {F10, F20, HALF};
static const DWORD nearer[3] = {F100, F2, QUARTER};

static void four_draws(void) {
    draw(&textures[0], NULL, NULL, NULL, 0xFFFFFFFFu);
    draw(&textures[0], rect, center, position, 0x80402010u);
    draw(&textures[1], NULL, NULL, position, 0xFF00FF00u);
    draw(&textures[0], NULL, center, nearer, 0x01020304u);
}

static void sorted(DWORD flags) {
    begin(flags);
    four_draws();
    plain("Flush", 10);
    plain("End", 11);
}

/* 多くの絵を積んで、バッファの使い方を見る。描く呼び出しは書き、絵ごとの呼び出しは書かない。 */
static void many(DWORD count) {
    DWORD i;
    put("many ");
    put_hex(count);
    put("\r\n");
    quiet = 1;
    for (i = 0; i < count; i++) {
        METHOD(sprite, 9, DRAW)(sprite, &textures[(i / 3000) % 2], NULL, NULL, NULL, i);
    }
    quiet = 0;
    plain("Flush", 10);
}

static void run(void) {
    static const DWORD flags[] = {0x00, 0x10, 0x30, 0x50, 0x90, 0x11, 0x12, 0x13, 0x14, 0x18, 0x1C, 0x110};
    static const DWORD stretched[16] = {F2, 0, 0, 0, 0, F4, 0, 0, 0, 0, F1, 0, F10, F20, 0, F1};
    static const DWORD identity[16] = {F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1};
    DWORD got[16];
    void *held = NULL;
    DWORD i;
    said("Create", D3DXCreateSprite(&device, &sprite));
    said("Create no device", D3DXCreateSprite(NULL, &held));
    said("Create no out", D3DXCreateSprite(&device, NULL));
    said("GetDevice", METHOD(sprite, 3, OUT_OF)(sprite, &held));
    put(held == (void *)&device ? "same device\r\n" : "other device\r\n");
    said("GetDevice null", METHOD(sprite, 3, OUT_OF)(sprite, NULL));
    said("GetTransform", METHOD(sprite, 4, OUT_OF)(sprite, got));
    words("transform", got, 16);
    said("Draw before Begin", METHOD(sprite, 9, DRAW)(sprite, &textures[0], NULL, NULL, NULL, 0xFFFFFFFFu));
    plain("Flush before Begin", 10);
    plain("End before Begin", 11);
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        sorted(flags[i]);
    }
    begin(0x10);
    begin(0x10);
    draw(NULL, NULL, NULL, NULL, 0xFFFFFFFFu);
    plain("End with nothing", 11);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, stretched));
    said("GetTransform", METHOD(sprite, 4, OUT_OF)(sprite, got));
    words("transform", got, 16);
    begin(0x10);
    draw(&textures[0], rect, center, position, 0xFFFFFFFFu);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    draw(&textures[0], rect, center, position, 0xFFFFFFFFu);
    plain("End", 11);
    said("SetWorldViewLH", METHOD(sprite, 7, WORLD)(sprite, stretched, identity));
    sorted(0x1C);
    said("SetWorldViewRH", METHOD(sprite, 6, WORLD)(sprite, identity, stretched));
    sorted(0x18);
    plain("OnLostDevice", 12);
    plain("OnResetDevice", 13);
    sorted(0x10);
    begin(0x10);
    four_draws();
    begin(0x10);
    many(3000);
    many(2000);
    many(9000);
    many(1);
    plain("End", 11);
    begin(0x10);
    plain("OnLostDevice begun", 12);
    said("Draw after lost", METHOD(sprite, 9, DRAW)(sprite, &textures[0], NULL, NULL, NULL, 0xFFFFFFFFu));
    plain("End", 11);
    plain("OnResetDevice", 13);
    plain("AddRef", 1);
    plain("Release", 2);
    plain("Release begun", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (page = 0; page < 2; page++) {
        put("page ");
        put_hex(page);
        put("\r\n");
        vertex_made = 0;
        block_made = 0;
        index_made = 0;
        sprite = NULL;
        run();
    }
    put("d3dxsprite: end\r\n");
    ExitProcess(42);
}
