/*
 * D3DXCreateEffect で、コンパイル済みの効果を読み、ID3DXEffect の問い合わせの方法を呼ぶ。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。ハンドルは番地なので、初めに出た順の番号で書く。
 */
#define D3DXGLYPH
#define D3DXFX
#include "d3dxfont.c"
#include "d3dxfxdata.h"

typedef const char *D3DXHANDLE;
IMPORT HRESULT WINAPI D3DXCreateEffect(void *device, const void *data, UINT length, const void *defines, void *include, DWORD flags, void *pool, void **effect, void **errors);

typedef HRESULT(WINAPI *EFFECT_DESC_OF)(void *, void *);
typedef HRESULT(WINAPI *DESC_AT)(void *, D3DXHANDLE, void *);
typedef D3DXHANDLE(WINAPI *CHILD_OF)(void *, D3DXHANDLE, DWORD);
typedef D3DXHANDLE(WINAPI *NAMED_OF)(void *, D3DXHANDLE, const char *);

/* 偽のシェーダー。D3DX は作った後に GetDevice と GetFunction で作った中身を読み戻す。 */
typedef struct {
    void **table;
    const DWORD *code;
    const char *name;
} Shader;

/* 版の語の後の命令を数えて、終わりの語までのバイト数。 */
static DWORD code_bytes(const DWORD *code) {
    DWORD at = 1;
    while (code[at] != 0x0000FFFF && at < 0x4000) {
        DWORD token = code[at];
        /* 2.0 より前の命令の語は長さを持たない (def の定数の上の桁は長さでない)。 */
        at += 1 + ((token & 0xFFFF) == 0xFFFE ? (token >> 16) & 0x7FFF : (code[0] & 0xFF00) < 0x200 ? 0 : (token >> 24) & 0xF);
    }
    return 4 * (at + 1);
}

static HRESULT WINAPI shader_query(void *self, const void *iid, void **out) {
    (void)self;
    (void)iid;
    *out = NULL;
    put("  shader QueryInterface\r\n");
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI shader_add_ref(void *self) {
    put("  ");
    put(((Shader *)self)->name);
    put(" AddRef\r\n");
    return 2;
}

static DWORD WINAPI shader_release(void *self) {
    put("  ");
    put(((Shader *)self)->name);
    put(" Release\r\n");
    return 1;
}

static HRESULT WINAPI shader_device(void *self, void **out) {
    put("  ");
    put(((Shader *)self)->name);
    put(" GetDevice\r\n");
    *out = &device;
    return 0;
}

static HRESULT WINAPI shader_function(void *self, BYTE *data, UINT *size) {
    const Shader *shader = self;
    DWORD i, bytes = code_bytes(shader->code);
    put("  ");
    put(shader->name);
    put(data == NULL ? " GetFunction size\r\n" : " GetFunction\r\n");
    if (data != NULL) {
        for (i = 0; i < bytes; i++) {
            data[i] = ((const BYTE *)shader->code)[i];
        }
    }
    *size = bytes;
    return 0;
}

static void *shader_table[] = {(void *)shader_query, (void *)shader_add_ref, (void *)shader_release, (void *)shader_device, (void *)shader_function};
static Shader vertex_shader = {shader_table, NULL, "vertex"};
static Shader pixel_shader = {shader_table, NULL, "pixel"};

#ifdef D3DXFXPASS
/* どのシェーダーを付けたかを番号で分けるために、作るたびに別の物を返す。 */
static Shader made_shaders[32];
static DWORD made_count;
#endif

static void fx_shader(DWORD slot, const DWORD *code, void **out) {
    Shader *shader = slot == 91 ? &vertex_shader : &pixel_shader;
#ifdef D3DXFXPASS
    made_shaders[made_count % 32] = *shader;
    shader = &made_shaders[made_count % 32];
    made_count++;
    line("made shader", made_count);
#endif
#ifdef D3DXFXCLONE
    /* 複製は後で読み戻すので、装置と同じく中身を写して持つ (渡された番地の中身は呼び出しの間だけのもの)。 */
    {
        static DWORD codes[32][1024];
        DWORD *held = codes[made_count % 32], i, words_of = code_bytes(code) / 4;
        for (i = 0; i < words_of && i < 1024; i++) {
            held[i] = code[i];
        }
        shader->code = held;
    }
#else
    shader->code = code;
#endif
    line("code bytes", code_bytes(code));
    *out = shader;
}

static void *effect;
static D3DXHANDLE seen[128];
static DWORD seen_count;

/* ハンドルを初めに出た順の番号で書く (NULL は 0)。 */
static void handle(const char *what, D3DXHANDLE found) {
    DWORD i;
    for (i = 0; i < seen_count && seen[i] != found; i++) {
    }
    if (found != NULL && i == seen_count && seen_count < 128) {
        seen[seen_count++] = found;
    }
    line(what, found == NULL ? 0 : i + 1);
}

static void text(const char *what, const char *found) {
    put(what);
    put("=");
    put(found == NULL ? "(null)" : found);
    put("\r\n");
}

static void annotations(D3DXHANDLE of, DWORD count);

static void parameter(D3DXHANDLE at, int depth) {
    struct {
        const char *name, *semantic;
        DWORD class_of, type, rows, columns, elements, annotations, members, flags, bytes;
    } desc;
    DWORD i, children;
    HRESULT found = METHOD(effect, 4, DESC_AT)(effect, at, &desc);
    said("GetParameterDesc", found);
    if (found != 0) {
        return;
    }
    text("name", desc.name);
    text("semantic", desc.semantic);
    words("shape", &desc.class_of, 9);
    annotations(at, desc.annotations);
    children = desc.elements != 0 ? desc.elements : desc.members;
    for (i = 0; i < children && depth < 3; i++) {
        D3DXHANDLE child = desc.elements != 0 ? METHOD(effect, 11, CHILD_OF)(effect, at, i) : METHOD(effect, 8, CHILD_OF)(effect, at, i);
        handle("child", child);
        parameter(child, depth + 1);
    }
    handle("past", METHOD(effect, 11, CHILD_OF)(effect, at, children));
}

static void annotations(D3DXHANDLE of, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        D3DXHANDLE at = METHOD(effect, 18, CHILD_OF)(effect, of, i);
        handle("annotation", at);
        parameter(at, 1);
    }
    handle("past annotation", METHOD(effect, 18, CHILD_OF)(effect, of, count));
}

static void passes(D3DXHANDLE technique, DWORD count) {
    DWORD i;
    for (i = 0; i <= count; i++) {
        struct {
            const char *name;
            DWORD annotations;
            const DWORD *vertex, *pixel;
        } desc;
        D3DXHANDLE pass = METHOD(effect, 14, CHILD_OF)(effect, technique, i);
        handle("pass", pass);
        if (pass != NULL) {
            HRESULT found = METHOD(effect, 6, DESC_AT)(effect, pass, &desc);
            said("GetPassDesc", found);
            if (found == 0) {
                text("name", desc.name);
                line("annotations", desc.annotations);
                line("vertex", desc.vertex == NULL ? 0 : desc.vertex[0]);
                line("pixel", desc.pixel == NULL ? 0 : desc.pixel[0]);
                if (desc.name != NULL) {
                    handle("by name", METHOD(effect, 15, NAMED_OF)(effect, technique, desc.name));
                }
                annotations(pass, desc.annotations);
            }
        }
    }
}

/* ハンドルの代わりに名前の文字列を渡す。 */
static void named_as_handle(void) {
    struct {
        const char *name, *semantic;
        DWORD class_of, type, rows, columns, elements, annotations, members, flags, bytes;
    } desc;
    struct {
        const char *name;
        DWORD passes, annotations;
    } technique;
    HRESULT found = METHOD(effect, 4, DESC_AT)(effect, "light", &desc);
    said("GetParameterDesc by string", found);
    if (found == 0) {
        text("name", desc.name);
    }
    found = METHOD(effect, 5, DESC_AT)(effect, "t1", &technique);
    said("GetTechniqueDesc by string", found);
    if (found == 0) {
        text("name", technique.name);
    }
    handle("element of string", METHOD(effect, 11, CHILD_OF)(effect, "list", 1));
    handle("member of string", METHOD(effect, 8, CHILD_OF)(effect, "light", 1));
    handle("by name under string", METHOD(effect, 9, NAMED_OF)(effect, "light", "dir"));
}

static void queried(const DWORD *data, DWORD length_of) {
    struct {
        const char *creator;
        DWORD parameters, techniques, functions;
    } desc;
    static const char *const NAMES[] = {"one", "light.power", "list[1]", "list[2]", "annotated@max", "light.none", "", "t0", "world", "wvp", "s", "image", "tint", "One", "T0", "light.Power"};
    void *errors = NULL;
    DWORD i;
    seen_count = 0;
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, length_of, NULL, NULL, 0, NULL, &effect, &errors));
    line("errors", errors != NULL);
    if (effect == NULL) {
        return;
    }
    said("GetDesc", METHOD(effect, 3, EFFECT_DESC_OF)(effect, &desc));
    text("creator", desc.creator);
    words("counts", &desc.parameters, 3);
    for (i = 0; i <= desc.parameters; i++) {
        D3DXHANDLE at = METHOD(effect, 8, CHILD_OF)(effect, NULL, i);
        handle("parameter", at);
        if (at != NULL) {
            parameter(at, 0);
        }
    }
    for (i = 0; i <= desc.techniques; i++) {
        struct {
            const char *name;
            DWORD passes, annotations;
        } technique;
        D3DXHANDLE at = ((D3DXHANDLE(WINAPI *)(void *, DWORD))(*(void ***)effect)[12])(effect, i);
        handle("technique", at);
        if (at != NULL) {
            HRESULT found = METHOD(effect, 5, DESC_AT)(effect, at, &technique);
            said("GetTechniqueDesc", found);
            if (found == 0) {
                text("name", technique.name);
                words("shape", &technique.passes, 2);
                annotations(at, technique.annotations);
                passes(at, technique.passes);
            }
        }
    }
    for (i = 0; i < sizeof NAMES / sizeof *NAMES; i++) {
        put(NAMES[i]);
        handle(": by name", METHOD(effect, 9, NAMED_OF)(effect, NULL, NAMES[i]));
        handle("technique by name", ((D3DXHANDLE(WINAPI *)(void *, const char *))(*(void ***)effect)[13])(effect, NAMES[i]));
    }
    handle("by semantic", METHOD(effect, 10, NAMED_OF)(effect, NULL, "POSITION"));
    named_as_handle();
    line("AddRef", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[1])(effect));
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

#if !defined(D3DXFXSET) && !defined(D3DXFXPASS)
void entry(void) {
    (void)plain_font;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    queried(VALUES_EFFECT, sizeof VALUES_EFFECT);
    queried(SHADERS_EFFECT, sizeof SHADERS_EFFECT);
    put("d3dxfx: end\r\n");
    ExitProcess(42);
}
#endif
