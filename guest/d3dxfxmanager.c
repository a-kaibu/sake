/*
 * ID3DXEffect の SetStateManager と GetStateManager が何を返し、状態マネージャーがある時に効果が装置と
 * マネージャーに何を呼ぶか。
 *
 * 装置は d3dxsprite.c の手で作った表、マネージャーも手で作った表で、呼ばれた方法を書く。
 */
#define D3DXFXAPPLY
#define D3DXFXMANAGER
#include "d3dxfxpass.h"

#include "d3dxfxapply.h"

/* 状態のブロックを作る間に D3DX の渡す値は、書かれるたびに変わるとは限らない中身なので、状態の番号だけを書く。 */
static const char *recorded_kinds(DWORD slot, const char *kinds) {
    if (!recording) {
        return kinds;
    }
    switch (slot) {
    case 53: /* LightEnable */
    case 57: /* SetRenderState */
        return "v";
    case 67: /* SetTextureStageState */
    case 69: /* SetSamplerState */
        return "vv";
    case 79: /* SetNPatchMode */
    case 89: /* SetFVF */
        return "";
    default:
        return kinds;
    }
}

typedef HRESULT(WINAPI *MANAGER_SET)(void *, void *);
typedef HRESULT(WINAPI *MANAGER_GET)(void *, void **);

typedef struct {
    void *const *table;
    const char *name;
    DWORD count;
    /* この欄の呼び出しは失敗する。 */
    DWORD failing;
    /* この欄の呼び出しは、別の答えで失敗する。 */
    DWORD refusing;
    /* この欄の呼び出しは S_FALSE を答える。 */
    DWORD doubting;
} Manager;

static HRESULT called(Manager *self, DWORD slot, const char *name, DWORD a, DWORD b) {
    put("  ");
    put(self->name);
    put(" ");
    put(name);
    put(" ");
    put_hex(a);
    put(" ");
    put_hex(b);
    put("\r\n");
    return slot == self->failing ? (HRESULT)0x80004005u : slot == self->refusing ? (HRESULT)0x80070057u : slot == self->doubting ? 1 : 0;
}

static HRESULT WINAPI manager_query(Manager *self, const void *iid, void **out_object) {
    (void)iid;
    called(self, 0, "QueryInterface", 0, 0);
    *out_object = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI manager_add_ref(Manager *self) {
    self->count++;
    called(self, 1, "AddRef", self->count, 0);
    return self->count;
}
static DWORD WINAPI manager_release(Manager *self) {
    self->count--;
    called(self, 2, "Release", self->count, 0);
    return self->count;
}
static HRESULT WINAPI manager_transform(Manager *self, DWORD state, const DWORD *matrix) {
    HRESULT hr = called(self, 3, "SetTransform", state, 0);
    words("matrix", matrix, 16);
    return hr;
}
static HRESULT WINAPI manager_material(Manager *self, const DWORD *material) {
    HRESULT hr = called(self, 4, "SetMaterial", 0, 0);
    words("material", material, 17);
    return hr;
}
static HRESULT WINAPI manager_light(Manager *self, DWORD at, const DWORD *light) {
    HRESULT hr = called(self, 5, "SetLight", at, 0);
    words("light", light, 26);
    return hr;
}
static HRESULT WINAPI manager_enable(Manager *self, DWORD at, DWORD on) {
    return called(self, 6, "LightEnable", at, on);
}
static HRESULT WINAPI manager_render(Manager *self, DWORD state, DWORD value) {
    return called(self, 7, "SetRenderState", state, value);
}
static HRESULT WINAPI manager_texture(Manager *self, DWORD stage, void *texture) {
    DWORD which = texture == &textures[0] ? 1 : texture == &textures[1] ? 2 : texture == NULL ? 0 : 0xffffffffu;
    return called(self, 8, "SetTexture", stage, which);
}
static HRESULT WINAPI manager_stage(Manager *self, DWORD stage, DWORD state, DWORD value) {
    HRESULT hr = called(self, 9, "SetTextureStageState", stage, state);
    line("value", value);
    return hr;
}
static HRESULT WINAPI manager_sampler(Manager *self, DWORD sampler, DWORD state, DWORD value) {
    HRESULT hr = called(self, 10, "SetSamplerState", sampler, state);
    line("value", value);
    return hr;
}
static HRESULT WINAPI manager_patch(Manager *self, float segments) {
    return called(self, 11, "SetNPatchMode", *(const DWORD *)&segments, 0);
}
static HRESULT WINAPI manager_format(Manager *self, DWORD format) {
    return called(self, 12, "SetFVF", format, 0);
}
static DWORD shader_number(const void *shader) {
    return shader == NULL ? 0 : (DWORD)((const Shader *)shader - made_shaders) + 1;
}
static HRESULT WINAPI manager_vertex(Manager *self, const void *shader) {
    return called(self, 13, "SetVertexShader", shader_number(shader), 0);
}
static HRESULT WINAPI manager_vertex_f(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 14, "SetVertexShaderConstantF", start, count);
    words("constants", data, 4 * count);
    return hr;
}
static HRESULT WINAPI manager_vertex_i(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 15, "SetVertexShaderConstantI", start, count);
    words("constants", data, 4 * count);
    return hr;
}
static HRESULT WINAPI manager_vertex_b(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 16, "SetVertexShaderConstantB", start, count);
    words("constants", data, count);
    return hr;
}
static HRESULT WINAPI manager_pixel(Manager *self, const void *shader) {
    return called(self, 17, "SetPixelShader", shader_number(shader), 0);
}
static HRESULT WINAPI manager_pixel_f(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 18, "SetPixelShaderConstantF", start, count);
    words("constants", data, 4 * count);
    return hr;
}
static HRESULT WINAPI manager_pixel_i(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 19, "SetPixelShaderConstantI", start, count);
    words("constants", data, 4 * count);
    return hr;
}
static HRESULT WINAPI manager_pixel_b(Manager *self, DWORD start, const DWORD *data, DWORD count) {
    HRESULT hr = called(self, 20, "SetPixelShaderConstantB", start, count);
    words("constants", data, count);
    return hr;
}

static void *const MANAGER_TABLE[21] = {
    manager_query, manager_add_ref, manager_release, manager_transform, manager_material, manager_light, manager_enable,
    manager_render, manager_texture, manager_stage, manager_sampler, manager_patch, manager_format, manager_vertex,
    manager_vertex_f, manager_vertex_i, manager_vertex_b, manager_pixel, manager_pixel_f, manager_pixel_i, manager_pixel_b,
};

static Manager first = {MANAGER_TABLE, "first", 1, 0, 0, 0};
static Manager second = {MANAGER_TABLE, "second", 1, 0, 0, 0};

static void set_manager(const char *what, Manager *manager) {
    put(what);
    said(": SetStateManager", METHOD(effect, 71, MANAGER_SET)(effect, manager));
}

static void get_manager(void) {
    void *got = (void *)0x1234;
    said("GetStateManager", METHOD(effect, 72, MANAGER_GET)(effect, &got));
    put("got=");
    put(got == &first ? "first" : got == &second ? "second" : got == NULL ? "(null)" : "?");
    put("\r\n");
}

static void answers(void) {
    if (!created("answers", PASS_STATES, sizeof PASS_STATES)) {
        return;
    }
    get_manager();
    said("GetStateManager null", METHOD(effect, 72, MANAGER_GET)(effect, NULL));
    set_manager("null first", NULL);
    set_manager("first", &first);
    set_manager("first again", &first);
    get_manager();
    set_manager("second", &second);
    get_manager();
    set_manager("null", NULL);
    get_manager();
    set_manager("first", &first);
    release();
}

static void through(const char *name, const DWORD *data, DWORD bytes, const char *changed) {
    DWORD flags;
    if (!created(name, data, bytes)) {
        return;
    }
    set_manager(name, &first);
    for (flags = 0; flags < 2; flags++) {
        UINT count = begin("Begin", flags), i;
        for (i = 0; i < count; i++) {
            pass(i);
            set_float(changed, 0.5f + (float)i);
            plain("CommitChanges", 65);
            plain("EndPass", 66);
        }
        plain("End", 67);
    }
    said("ValidateTechnique", METHOD(effect, 60, CHOOSE)(effect, METHOD(effect, 59, CURRENT_OF)(effect)));
    release();
}

/* Begin の後でマネージャーを替える。 */
static void switched(void) {
    if (!created("switched", PASS_STATES, sizeof PASS_STATES)) {
        return;
    }
    begin("Begin", 0);
    set_manager("after Begin", &first);
    pass(0);
    set_manager("inside pass", &second);
    set_float("fog", 2.0f);
    plain("CommitChanges", 65);
    set_manager("null inside pass", NULL);
    set_float("fog", 3.0f);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    set_manager("before End", &first);
    plain("End", 67);
    release();
}

/* マネージャーの呼び出しが失敗する。 */
static void failing(DWORD slot, const DWORD *data, DWORD bytes) {
    if (!created("failing", data, bytes)) {
        return;
    }
    first.failing = slot;
    set_manager("failing", &first);
    begin("Begin", 1);
    pass(0);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    plain("End", 67);
    first.failing = 0;
    release();
}

/* どの失敗の答えが返るかと、CommitChanges と成功の答え。 */
static void answered(DWORD failing_slot, DWORD refusing_slot, DWORD doubting_slot, int after) {
    if (!created("answered", PASS_STATES, sizeof PASS_STATES)) {
        return;
    }
    set_manager("answered", &first);
    begin("Begin", 1);
    if (!after) {
        first.failing = failing_slot;
        first.refusing = refusing_slot;
        first.doubting = doubting_slot;
    }
    pass(0);
    first.failing = failing_slot;
    first.refusing = refusing_slot;
    first.doubting = doubting_slot;
    set_float("fog", 2.0f);
    plain("CommitChanges", 65);
    plain("CommitChanges again", 65);
    said("BeginPass inside", METHOD(effect, 64, PASS)(effect, 1));
    plain("EndPass", 66);
    plain("End", 67);
    first.failing = 0;
    first.refusing = 0;
    first.doubting = 0;
    release();
}

/* 状態のブロックを作る呼び出し。 */
static void blocks_of(const char *what, const DWORD *data, DWORD bytes, DWORD flags) {
    if (!created(what, data, bytes)) {
        return;
    }
    begin("Begin", flags);
    plain("End", 67);
    begin("Begin again", flags);
    plain("End", 67);
    begin("Begin all", 0);
    plain("End", 67);
    release();
}

void entry(void) {
    (void)plain_font;
    (void)parameter;
    (void)queried;
    (void)scenes;
    (void)every_pass;
    (void)set_whole;
    (void)set_texture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    put("d3dxfxmanager: start\r\n");
    answers();
    through("states", PASS_STATES, sizeof PASS_STATES, "fog");
    through("fixed", PASS_FIXED, sizeof PASS_FIXED, "fog");
    through("shaders", PASS_SHADERS, sizeof PASS_SHADERS, "time");
    switched();
    failing(7, PASS_STATES, sizeof PASS_STATES);
    failing(14, PASS_SHADERS, sizeof PASS_SHADERS);
    failing(13, PASS_SHADERS, sizeof PASS_SHADERS);
    /* 7 は描画の状態、8 はテクスチャ、9 は段の状態。 */
    answered(7, 8, 0, 0);
    answered(8, 7, 0, 0);
    answered(9, 8, 0, 0);
    answered(0, 0, 7, 0);
    answered(7, 0, 0, 1);
    blocks_of("no shader state", PASS_STATES, sizeof PASS_STATES, 2);
    blocks_of("no sampler state", PASS_STATES, sizeof PASS_STATES, 4);
    blocks_of("neither", PASS_STATES, sizeof PASS_STATES, 6);
    blocks_of("shader blocks", PASS_SHADERS, sizeof PASS_SHADERS, 0);
    blocks_of("shader blocks without samplers", PASS_SHADERS, sizeof PASS_SHADERS, 4);
    put("d3dxfxmanager: end\r\n");
    ExitProcess(42);
}
