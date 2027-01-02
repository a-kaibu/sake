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
#ifdef D3DXFX
static void fx_shader(DWORD slot, const DWORD *code, void **out);
#endif
#ifdef D3DXFXPASS
/* d3dxfxpass.c の書く、呼び出しの指す中身。 */
static void fx_data(DWORD slot, const DWORD *a);
#endif
#if defined(D3DXFXMANAGER) || defined(D3DXFXRECORDED)
/* 呼ぶ側の選ぶ、書く引数。 */
static const char *recorded_kinds(DWORD slot, const char *kinds);
#endif
#ifdef D3DXFXVALID
/* d3dxfxvalid.c の選ぶ、書かない呼び出しと、装置の呼び出しの戻り値。 */
static DWORD fx_hidden(DWORD slot);
static DWORD fx_result(DWORD slot, const DWORD *a);
#endif
static DWORD called_block(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_vertices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_indices(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_texture(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);

static DWORD called_factory(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_surface(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
static DWORD called_other(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a);
#ifdef D3DXFONT
/* d3dxfont.c の作るテクスチャ。 */
static void font_texture(DWORD *a);
static int font_method(const void *self, DWORD slot, const DWORD *a, DWORD *answer);
#endif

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
/* 状態のブロックの入れ物。使い回すと別の番号の物になるので、多く持つ試験は数を増やす。 */
#ifdef D3DXFXMANAGER
#define STATE_BLOCKS 256
#else
#define STATE_BLOCKS 8
#endif
static Object blocks[STATE_BLOCKS];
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
static const unsigned char *bound;
static DWORD colors_only;
static DWORD releases;
static DWORD refused_buffers;
/* 行列で w の割り算をした場面。逆数の近似は CPU の製造元で最後のビットが違うので、位置の下 4 ビットを丸めて書く。 */
static DWORD inexact;

/* 頂点 (6 語) の並びの位置を丸めた写し。 */
static const DWORD *coarse(const DWORD *data, DWORD count) {
    static DWORD copy[288];
    DWORD i;
    for (i = 0; i < count && i < 288; i++) {
        copy[i] = i % 6 < 3 ? (data[i] + 8) & ~15u : data[i];
    }
    return copy;
}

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

/* 四角形ごとの最初の頂点の色。 */
static void colors(const DWORD *data, DWORD quads) {
    DWORD i;
    put("    colors");
    for (i = 0; i < quads && i < 64; i++) {
        put(i % 8 == 0 ? "\r\n     " : " ");
        put_hex(data[24 * i + 3]);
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

/* 頁 0 は全部 0、頁 1 は全部の印。ほかは一つの能力だけを立てる。 */
static void caps(DWORD *to) {
    fill(to, page == 1 ? 0xFFFFFFFFu : 0, 76);
    if (page == 0) {
        return;
    }
    to[0] = 1;
    to[1] = 0;
    to[22] = 4096;
    to[23] = 4096;
    to[27] = page == 1 ? 16 : 4;
    to[37] = 8;
    to[38] = 8;
    to[40] = 8;
    to[47] = 16;
    to[49] = 0xFFFE0300u;
    to[51] = 0xFFFF0300u;
    if (page == 2) {
        to[13] = 0x10;       /* AlphaCmpCaps: GREATER だけ */
        to[16] = 0x00000400; /* TextureFilterCaps: MINFANISOTROPIC だけ */
    }
    if (page == 3) {
        to[13] = 0xEF;       /* GREATER 以外 */
        to[16] = 0x04000000; /* MAGFANISOTROPIC だけ */
    }
    if (page == 4) {
        to[16] = 0x00020000; /* MIPFLINEAR だけ */
    }
}

static Object *new_block(void) {
    Object *made = &blocks[block_made % STATE_BLOCKS];
    made->table = block_table;
    made->number = ++block_made;
#ifdef D3DXFXVALID
    /* EndStateBlock の行を書かないので、作ったブロックの行も書かない。 */
    return made;
#endif
    put("    made block ");
    put_hex(made->number);
    put("\r\n");
    return made;
}

static DWORD called_device(void *self, DWORD slot, const char *name, const char *kinds, const DWORD *a) {
    DWORD *to;
    (void)self;
#ifdef D3DXFXVALID
    quiet = fx_hidden(slot);
#endif
#ifdef D3DXFXCLONE
    if (self != (void *)&device && !quiet) {
        put("  [other]\r\n");
    }
#endif
#if defined(D3DXFXMANAGER) || defined(D3DXFXRECORDED)
    kinds = recorded_kinds(slot, kinds);
#endif
    traced("", 0, name, kinds, a);
#ifdef D3DXFXVALID
    quiet = 0;
#endif
#ifdef D3DXFXPASS
    fx_data(slot, a);
#endif
#ifdef D3DXFXVALID
    if (fx_result(slot, a) != 0) {
        return fx_result(slot, a);
    }
#endif
    switch (slot) {
#ifdef D3DXFONT
    case 0: /* QueryInterface(iid, out): 持たない。 */
        words("iid", (const DWORD *)a[0], 4);
        *(void **)a[1] = NULL;
        return 0x80004002u;
#endif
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
#ifdef D3DXFONT
        font_texture((DWORD *)a);
#else
        *(void **)a[6] = &textures[0];
#endif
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
#ifdef D3DXFX
        fx_shader(slot, (const DWORD *)a[0], (void **)a[1]);
#else
        *(void **)a[1] = &shader;
#endif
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
        if (slot == 26 && refused_buffers) {
            return 0x8876017Cu;
        }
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
        const DWORD *data = (const DWORD *)bound + from;
        if (colors_only) {
            colors(data, size / 24);
        } else {
            DWORD shown = quiet ? 6 : size < 288 ? size : 288;
            words("drawn", inexact ? coarse(data, shown) : data, shown);
        }
        break;
    }
    case 100: /* SetStreamSource(stream, buffer, offset, stride) */
        if (a[1] != 0) {
            bound = ((const Buffer *)a[1])->data;
        }
        break;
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
#ifdef D3DXFXVALID
    /* ブロックの呼び出しの並びは d3dxfxsave.c が実機の装置で見るので、ここでは書かない。 */
    (void)self;
    (void)name;
    (void)kinds;
    (void)a;
#else
    traced("block ", ((const Object *)self)->number, name, kinds, a);
#endif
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
    if (quiet && slot == 2) {
        releases++;
    }
    traced("texture ", texture->number, name, kinds, a);
#ifdef D3DXFONT
    {
        DWORD answer;
        if (font_method(self, slot, a, &answer)) {
            return answer;
        }
    }
#endif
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

#ifndef D3DXFONT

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
    releases = 0;
    plain("Flush", 10);
    quiet = 0;
    put("released ");
    put_hex(releases);
    put("\r\n");
}

static void created(void) {
    said("Create", D3DXCreateSprite(&device, &sprite));
    begin(0x10);
    draw(&textures[0], NULL, NULL, NULL, 0xFFFFFFFFu);
    plain("End", 11);
    plain("Release", 2);
}

/* 重なりの順を見る。色が何番目の Draw かを表す。 */
static void mixed(DWORD flags, DWORD count) {
    static const DWORD depth[5] = {0x3F000000u, 0x3E800000u, 0x3F400000u, 0x3E800000u, 0x3F000000u};
    static const DWORD which[7] = {1, 0, 1, 0, 0, 1, 1};
    DWORD i;
    put("mixed ");
    put_hex(count);
    put("\r\n");
    begin(flags);
    for (i = 0; i < count; i++) {
        DWORD at[3] = {F10, F20, 0};
        at[2] = depth[i % 5];
        draw(&textures[which[i % 7]], NULL, NULL, at, i);
    }
    colors_only = 1;
    plain("Flush", 10);
    colors_only = 0;
    plain("End", 11);
}

/* 深さの並べ替えが中心と位置と変換のどれを見るか。 */
static void depths(DWORD flags) {
    static const DWORD center_far[3] = {F0, F0, 0x3E99999Au};     /* 0.3 */
    static const DWORD center_near[3] = {F0, F0, 0xBDCCCCCDu};    /* -0.1 */
    static const DWORD at_a[3] = {F10, F20, 0x3E4CCCCDu};         /* 0.2 */
    static const DWORD at_b[3] = {F10, F20, 0x3EE66666u};         /* 0.45 */
    begin(flags);
    draw(&textures[0], NULL, center_far, at_a, 1);
    draw(&textures[0], NULL, NULL, at_b, 2);
    draw(&textures[0], NULL, center_near, at_b, 3);
    draw(&textures[0], NULL, center_far, at_b, 4);
    colors_only = 1;
    plain("Flush", 10);
    colors_only = 0;
    plain("End", 11);
}

static void one(DWORD flags) {
    begin(flags);
    draw(&textures[0], rect, center, position, 0xFFFFFFFFu);
    draw(&textures[1], NULL, NULL, NULL, 0xFFFFFFFFu);
    draw(&textures[1], NULL, center, nearer, 0xFFFFFFFFu);
    plain("End", 11);
}

#define M1 0xBF800000u
#define F3 0x40400000u
#define P6 0x3F19999Au  /* 0.6 */
#define M6 0xBF19999Au
#define P8 0x3F4CCCCDu  /* 0.8 */
#define M8 0xBF4CCCCDu
#define X100 0x42C8999Au /* 100.3 */
#define Y50 0x424ACCCDu  /* 50.7 */
static const DWORD identity[16] = {F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1};
static const DWORD stretched[16] = {F2, 0, 0, 0, 0, F4, 0, 0, 0, 0, F1, 0, F10, F20, 0, F1};
static const DWORD turned[16] = {P8, P6, 0, 0, M6, P8, 0, 0, 0, 0, F1, 0, X100, Y50, 0, F1};
static const DWORD doubled[16] = {F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F2};
static const DWORD tripled[16] = {F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, F3};
static const DWORD receding[16] = {F1, 0, 0, 0x3A83126Fu, 0, F1, 0, 0x3B03126Fu, 0, 0, F1, 0, 0, 0, 0, F1};
static const DWORD flipped[16] = {F1, 0, 0, 0, 0, F1, 0, 0, 0, 0, M1, 0, 0, 0, F1, F1};
static const DWORD placed[16] = {0x3FCCCCCDu, 0x3F99999Au, 0, 0, 0xBFE66666u, 0x4019999Au, 0, 0,
                                 0, 0, F1, 0, F10, F20, F5, F1};     /* z 回転と (2, 3) 倍 */
static const DWORD looking[16] = {P6, 0, P8, 0, 0, F1, 0, 0, M8, 0, P6, 0, F2, F4, F10, F1}; /* y 回転 */
static const DWORD tilted[16] = {F1, 0, 0, 0, 0, P8, P6, 0, 0, M6, P8, 0, 0, 0, 0, F1};      /* x 回転 */

static const DWORD sized[16] = {F2, 0, 0, 0, 0, F5, 0, 0, 0, 0, F4, 0, F1, F2, F10, F1};

static void transforms(void) {
    static const DWORD *const each[] = {turned, doubled, tripled, receding};
    DWORD i;
    for (i = 0; i < 4; i++) {
        said("SetTransform", METHOD(sprite, 5, WITH)(sprite, each[i]));
        one(0x10);
    }
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, turned));
    one(0x14);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, flipped));
    depths(0x40);
    depths(0x80);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    depths(0x40);
    depths(0x80);
}

static void world_view(const char *name, DWORD slot, const DWORD *world, const DWORD *view) {
    said(name, METHOD(sprite, slot, WORLD)(sprite, world, view));
    one(0x10);
    one(0x14);
    one(0x18);
    one(0x1C);
    depths(0x40);
    depths(0x54);
}

/* 中心と位置の z を持つ四角形。 */
static void deep(DWORD flags) {
    static const DWORD middle[3] = {F4, F5, F2};
    static const DWORD at[3] = {F10, F20, F5};
    begin(flags);
    draw(&textures[0], rect, middle, at, 0xFFFFFFFFu);
    plain("End", 11);
}

/* SetWorldView を一度も呼んでいないスプライト。 */
static void before_views(void) {
    one(0x18);
    depths(0x44);
    depths(0x84);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, stretched));
    one(0x18);
    depths(0x44);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    one(0x18);
}

/* IUnknown、ID3DXSprite、ほかの IID の QueryInterface。 */
static void asked_interfaces(void) {
    static const DWORD ids[3][4] = {{0, 0, 0x000000C0u, 0x46000000u},
                                    {0xBA0B762Du, 0x43EC7D28u, 0x842FDCB9u, 0x14063B44u},
                                    {0xBA0B762Eu, 0x43EC7D28u, 0x842FDCB9u, 0x14063B44u}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *got = (void *)&device;
        said("QueryInterface", METHOD(sprite, 0, WORLD)(sprite, ids[i], &got));
        put(got == sprite ? "same sprite\r\n" : got == NULL ? "null\r\n" : "other\r\n");
        if (got == sprite) {
            plain("Release", 2);
        }
    }
}

/* 2 の冪でないテクスチャの範囲と、裏返した範囲。 */
static void odd_rects(void) {
    static const DWORD inside[4] = {1, 3, 34, 20};
    static const DWORD turned_over[4] = {30, 20, 10, 5};
    begin(0x10);
    draw(&textures[1], inside, NULL, NULL, 1);
    draw(&textures[1], turned_over, NULL, NULL, 2);
    draw(&textures[0], turned_over, center, position, 3);
    plain("End", 11);
}

/* 頂点のバッファを作れないときの Begin と、その後。 */
static void failing(void) {
    said("Create", D3DXCreateSprite(&device, &sprite));
    refused_buffers = 1;
    begin(0x10);
    draw(&textures[0], NULL, NULL, NULL, 0xFFFFFFFFu);
    plain("End", 11);
    refused_buffers = 0;
    begin(0x10);
    draw(&textures[0], NULL, NULL, NULL, 0xFFFFFFFFu);
    plain("End", 11);
    plain("Release", 2);
}

static void run(void) {
    static const DWORD flags[] = {0x00, 0x10, 0x30, 0x50, 0x90, 0x11, 0x12, 0x13, 0x14, 0x110};
    DWORD got[16];
    void *held = NULL;
    DWORD i;
    said("Create", D3DXCreateSprite(&device, &sprite));
    said("Create no device", D3DXCreateSprite(NULL, &held));
    said("Create no out", D3DXCreateSprite(&device, NULL));
    said("GetDevice", METHOD(sprite, 3, OUT_OF)(sprite, &held));
    put(held == (void *)&device ? "same device\r\n" : "other device\r\n");
    said("GetDevice null", METHOD(sprite, 3, OUT_OF)(sprite, NULL));
    asked_interfaces();
    said("GetTransform", METHOD(sprite, 4, OUT_OF)(sprite, got));
    words("transform", got, 16);
    said("Draw before Begin", METHOD(sprite, 9, DRAW)(sprite, &textures[0], NULL, NULL, NULL, 0xFFFFFFFFu));
    plain("Flush before Begin", 10);
    plain("End before Begin", 11);
    inexact = 1;
    before_views();
    inexact = 0;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        sorted(flags[i]);
    }
    begin(0x10);
    begin(0x10);
    draw(NULL, NULL, NULL, NULL, 0xFFFFFFFFu);
    plain("End with nothing", 11);
    begin(0x10);
    draw(&textures[0], NULL, NULL, NULL, 1);
    plain("Flush", 10);
    draw(&textures[0], NULL, NULL, NULL, 2);
    plain("Flush", 10);
    plain("Flush again", 10);
    plain("End", 11);
    mixed(0x30, 7);
    mixed(0x50, 7);
    mixed(0x90, 7);
    mixed(0x70, 7);
    mixed(0xB0, 7);
    mixed(0xD0, 7);
    mixed(0x50, 40);
    mixed(0x90, 40);
    mixed(0x30, 40);
    depths(0x40);
    depths(0x80);
    inexact = 1;
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, stretched));
    said("GetTransform", METHOD(sprite, 4, OUT_OF)(sprite, got));
    words("transform", got, 16);
    begin(0x10);
    draw(&textures[0], rect, center, position, 0xFFFFFFFFu);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    draw(&textures[0], rect, center, position, 0xFFFFFFFFu);
    plain("End", 11);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    odd_rects();
    transforms();
    world_view("SetWorldViewLH", 7, identity, identity);
    world_view("SetWorldViewRH", 6, identity, identity);
    world_view("SetWorldViewLH", 7, stretched, identity);
    world_view("SetWorldViewRH", 6, identity, stretched);
    world_view("SetWorldViewLH", 7, placed, identity);
    world_view("SetWorldViewLH", 7, identity, looking);
    world_view("SetWorldViewLH", 7, placed, looking);
    world_view("SetWorldViewRH", 6, placed, tilted);
    world_view("SetWorldViewLH", 7, identity, flipped);
    said("SetWorldViewLH", METHOD(sprite, 7, WORLD)(sprite, placed, looking));
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, turned));
    one(0x18);
    one(0x10);
    said("SetTransform", METHOD(sprite, 5, WITH)(sprite, identity));
    said("SetWorldViewLH", METHOD(sprite, 7, WORLD)(sprite, NULL, NULL));
    one(0x18);
    said("SetTransform null", METHOD(sprite, 5, WITH)(sprite, NULL));
    said("GetTransform null", METHOD(sprite, 4, OUT_OF)(sprite, NULL));
    said("SetWorldViewLH", METHOD(sprite, 7, WORLD)(sprite, placed, sized));
    one(0x18);
    deep(0x18);
    depths(0x48);
    depths(0x4C);
    depths(0x8C);
    said("SetWorldViewRH", METHOD(sprite, 6, WORLD)(sprite, sized, looking));
    one(0x1C);
    deep(0x1C);
    deep(0x10);
    depths(0x4C);
    depths(0x8C);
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
    four_draws();
    plain("OnLostDevice begun", 12);
    said("Draw after lost", METHOD(sprite, 9, DRAW)(sprite, &textures[0], NULL, NULL, NULL, 0xFFFFFFFFu));
    plain("End", 11);
    plain("OnResetDevice", 13);
    sorted(0x10);
    plain("AddRef", 1);
    plain("Release", 2);
    begin(0x10);
    four_draws();
    plain("Release begun", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (page = 0; page < 6; page++) {
        put("page ");
        put_hex(page);
        put("\r\n");
        vertex_made = 0;
        block_made = 0;
        index_made = 0;
        sprite = NULL;
        if (page == 0) {
            run();
        } else if (page == 5) {
            failing();
        } else {
            created();
        }
    }
    put("d3dxsprite: end\r\n");
    ExitProcess(42);
}

#endif
