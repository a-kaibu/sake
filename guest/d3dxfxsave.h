/* [`d3dxfxsave.c`]、[`d3dxfxflags.c`]、[`d3dxfxscope.c`] が共に使う、装置の用意と、装置の外の値の読み書き。 */
#include "d3d9target.h"
#include "d3d9states.h"

IMPORT HRESULT WINAPI D3DXCreateEffect(void *device, const void *data, UINT length, const void *defines, void *include, DWORD flags, void *pool, void **effect, void **errors);

typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *PLAIN)(void *);
typedef HRESULT(WINAPI *OBJECT)(void *, const char *, void *);

static const DWORD VERTEX_CODE[] = {0xfffe0101, 0x0000001f, 0x80000000, 0x900f0000, 0x00000001, 0xc00f0000, 0x90e40000, 0x0000ffff};
static const DWORD PIXEL_CODE[] = {0xffff0200, 0x02000001, 0x800f0800, 0xa0e40000, 0x0000ffff};

static void *vertex_shader;
static void *pixel_shader;

/* 今の効果の中身。 */
static const DWORD *effect_data;

/* 装置の外の値: シェーダーと、頂点のサンプラーの 257 段目。 */
static void outside(DWORD which) {
    call1(92, which == 0 ? 0 : (DWORD)vertex_shader);
    call1(107, which == 0 ? 0 : (DWORD)pixel_shader);
    call3(DEVICE9_SET_SAMPLER_STATE, 257, 6, 1 + which);
    call3(DEVICE9_SET_SAMPLER_STATE, 257, 1, 1 + which);
    call2(DEVICE9_SET_TEXTURE, 257, (DWORD)textures[which]);
}

static void outside_after(const char *name) {
    void *vertex = NULL, *pixel = NULL, *texture = NULL;
    DWORD words[5];
    call1(93, (DWORD)&vertex);
    call1(108, (DWORD)&pixel);
    call3(DEVICE9_GET_SAMPLER_STATE, 257, 6, (DWORD)&words[2]);
    call3(DEVICE9_GET_SAMPLER_STATE, 257, 1, (DWORD)&words[3]);
    call2(DEVICE9_GET_TEXTURE, 257, (DWORD)&texture);
    words[0] = vertex == NULL ? 0 : (vertex == vertex_shader ? 1 : 2);
    words[1] = pixel == NULL ? 0 : (pixel == pixel_shader ? 1 : 2);
    words[4] = texture == NULL ? 0 : (texture == textures[0] ? 1 : (texture == textures[1] ? 2 : 3));
    d3d_words(name, 0, words, 5);
    if (vertex != NULL) {
        SLOT(CALL0, vertex, D3D9_RELEASE)(vertex);
    }
    if (pixel != NULL) {
        SLOT(CALL0, pixel, D3D9_RELEASE)(pixel);
    }
    if (texture != NULL) {
        SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    }
}

static void refs(const char *name) {
    DWORD words[3];
    words[0] = count_of(dev);
    words[1] = count_of(textures[0]);
    words[2] = count_of(textures[1]);
    d3d_words(name, 0, words, 3);
}

static void passes(void *effect, UINT count) {
    UINT i;
    for (i = 0; i < count; i++) {
        line("BeginPass", SLOT(PASS, effect, 64)(effect, i));
        line("EndPass", SLOT(PLAIN, effect, 66)(effect));
    }
}

/* テクスチャ、バッファ、宣言、パレット、シェーダーを作り、二組の値を覚える。 */
static void set_up(void) {
    static const DWORD lists[2][6] = {
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x000A0004u, 0xFFu, 0x11u},
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x00050001u, 0xFFu, 0x11u},
    };
    static const DWORD colors[256];
    DWORD i;
    open_device(64, 48);
    for (i = 0; i < 2; i++) {
        textures[i] = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
        SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 112, 0, 0, MANAGED, (DWORD)&buffers[i], 0);
        SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 112, 0, 101, MANAGED, (DWORD)&indices[i], 0);
        call2(DEVICE9_CREATE_VERTEX_DECLARATION, (DWORD)lists[i], (DWORD)&declarations[i]);
        call2(DEVICE9_SET_PALETTE_ENTRIES, i + 1, (DWORD)colors);
    }
    call2(91, (DWORD)VERTEX_CODE, (DWORD)&vertex_shader);
    call2(106, (DWORD)PIXEL_CODE, (DWORD)&pixel_shader);
    give_all(0);
    line("values", take_all(values[0]));
    give_all(1);
    take_all(values[1]);
}
