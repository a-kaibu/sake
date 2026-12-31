/*
 * ID3DXEffect の値の読み書き。型の違う引数の全てに、全ての書き方を当て、値の語を書き出す。
 */
#define D3DXFXSET
#include "d3dxfx.c"
#include "d3dxfxsetdata.h"

typedef HRESULT(WINAPI *BYTES_AT)(void *, D3DXHANDLE, void *, DWORD);
typedef HRESULT(WINAPI *ONE_AT)(void *, D3DXHANDLE, DWORD);
typedef HRESULT(WINAPI *ONE_FLOAT_AT)(void *, D3DXHANDLE, float);
typedef HRESULT(WINAPI *OUT_AT)(void *, D3DXHANDLE, void *);
typedef D3DXHANDLE(WINAPI *CURRENT_OF)(void *);
typedef HRESULT(WINAPI *CHOOSE)(void *, D3DXHANDLE);
typedef HRESULT(WINAPI *DEVICE_OF)(void *, void **);

#define WORDS 40

int _fltused = 1;

/* KINDS_EFFECT の元の文。
 *
 *   float2 f2 = {1.5,2.5}; float3 f3 = {0.25,0.5,0.75}; bool4 b4 = {true,false,true,false}; int4 i4 = {1,2,3,4}; int oi = 3;
 *   row_major float3x2 rm32 = {1,2,3,4,5,6}; column_major float3x2 cm32 = {1,2,3,4,5,6}; row_major float4x4 rm44; int2x2 im = {1,2,3,4};
 *   float arr[3] = {1,2,3}; int iarr[3] = {4,5,6}; bool barr[3] = {true,false,true}; float4 v4a[2] = {1,2,3,4,5,6,7,8};
 *   float3 v3a[2] = {1,2,3,4,5,6}; float4x3 ma[2]; struct S { float a; int2 b; float3 c; }; S st[2] = {1,2,3,4,5,6,7,8,9,10,11,12};
 *   string str = "abc"; texture tex; technique a { pass p {} } technique b { pass p {} }
 */

static void dump(const char *name, const DWORD *data, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n   " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static float float_in[WORDS];
static DWORD int_in[WORDS];
static DWORD bool_in[WORDS];
static const void *pointers[3];

static void inputs(void) {
    static const float F[] = {2.75f, -3.5f, 0.0f, 1.0f, 100.25f, -0.0f, 0.5f, 3000000000.0f, 0.999f, -1.5f, 0.25f};
    static const DWORD I[] = {0x00332211u, 0xfffffff8u, 0, 7, 0x7fffffffu, 0x80402010u, 2};
    static const DWORD B[] = {5, 0, 1, 0xffffffffu, 0};
    DWORD i;
    for (i = 0; i < WORDS; i++) {
        float_in[i] = F[i % 11];
        int_in[i] = I[i % 7];
        bool_in[i] = B[i % 5];
    }
    pointers[0] = float_in;
    pointers[1] = float_in + 16;
    pointers[2] = float_in + 3;
}

static void clear_words(DWORD *data) {
    DWORD i;
    for (i = 0; i < WORDS; i++) {
        data[i] = 0xccccccccu;
    }
}

/* 読んだ結果を、書き換わった最後の語まで書く。 */
static void read_back(const char *what, HRESULT found, const DWORD *data) {
    DWORD count = WORDS;
    while (count > 0 && data[count - 1] == 0xccccccccu) {
        count--;
    }
    said(what, found);
    dump("  ", data, count);
}

static void get_value(const char *what, D3DXHANDLE at, DWORD bytes) {
    DWORD data[WORDS];
    clear_words(data);
    read_back(what, METHOD(effect, 21, BYTES_AT)(effect, at, data, bytes), data);
}

static void getters(D3DXHANDLE at, DWORD bytes) {
    DWORD data[WORDS];
    static const DWORD SINGLE[] = {23, 27, 31, 35, 39, 45};
    static const char *const SINGLE_NAMES[] = {"GetBool", "GetInt", "GetFloat", "GetVector", "GetMatrix", "GetMatrixTranspose"};
    static const DWORD MANY[] = {25, 29, 33, 37, 41, 47, 43, 49};
    static const char *const MANY_NAMES[] = {"GetBoolArray", "GetIntArray", "GetFloatArray", "GetVectorArray", "GetMatrixArray",
                                             "GetMatrixTransposeArray", "GetMatrixPointerArray", "GetMatrixTransposePointerArray"};
    DWORD i, count;
    get_value("GetValue", at, bytes);
    get_value("GetValue short", at, bytes - 4);
    get_value("GetValue long", at, bytes + 4);
    for (i = 0; i < 6; i++) {
        clear_words(data);
        read_back(SINGLE_NAMES[i], METHOD(effect, SINGLE[i], OUT_AT)(effect, at, data), data);
    }
    for (i = 0; i < 6; i++) {
        for (count = 1; count <= 3; count += 2) {
            if (i >= 3 && count == 3) {
                count = 2;
            }
            clear_words(data);
            line("count", count);
            read_back(MANY_NAMES[i], METHOD(effect, MANY[i], BYTES_AT)(effect, at, data, count), data);
            if (count == 2) {
                break;
            }
        }
    }
    for (i = 6; i < 8; i++) {
        DWORD first[WORDS], second[WORDS];
        void *out_pointers[2];
        clear_words(first);
        clear_words(second);
        out_pointers[0] = first;
        out_pointers[1] = second;
        read_back(MANY_NAMES[i], METHOD(effect, MANY[i], BYTES_AT)(effect, at, out_pointers, 2), first);
        read_back("  second", 0, second);
    }
}

static void setters(D3DXHANDLE at, DWORD bytes) {
    DWORD saved[WORDS];
    DWORD i;
    static const struct {
        const char *name;
        DWORD slot, argument;
    } ONE[] = {{"SetBool 5", 22, 5},        {"SetBool 0", 22, 0},   {"SetInt color", 26, 0x80402010u},
               {"SetInt -8", 26, 0xfffffff8u}, {"SetInt 0", 26, 0}};
    static const struct {
        const char *name;
        DWORD slot;
        const void *data;
        DWORD count;
    } MANY[] = {{"SetBoolArray 3", 24, bool_in, 3},
                {"SetBoolArray 0", 24, bool_in, 0},
                {"SetBoolArray 20", 24, bool_in, 20},
                {"SetIntArray 3", 28, int_in, 3},
                {"SetIntArray 20", 28, int_in, 20},
                {"SetFloatArray 1", 32, float_in, 1},
                {"SetFloatArray 3", 32, float_in, 3},
                {"SetFloatArray 40", 32, float_in, 40},
                {"SetVectorArray 1", 36, float_in, 1},
                {"SetVectorArray 2", 36, float_in, 2},
                {"SetVectorArray 3", 36, float_in, 3},
                {"SetMatrixArray 1", 40, float_in, 1},
                {"SetMatrixArray 2", 40, float_in, 2},
                {"SetMatrixPointerArray 2", 42, pointers, 2},
                {"SetMatrixTransposeArray 2", 46, float_in, 2},
                {"SetMatrixTransposePointerArray 2", 48, pointers, 2},
                {"SetValue floats", 20, float_in, 0},
                {"SetValue ints", 20, int_in, 0},
                {"SetValue short", 20, int_in, 1}};
    static const struct {
        const char *name;
        DWORD slot;
    } WHOLE[] = {{"SetVector", 34}, {"SetMatrix", 38}, {"SetMatrixTranspose", 44}};
    clear_words(saved);
    METHOD(effect, 21, BYTES_AT)(effect, at, saved, bytes);
    for (i = 0; i < sizeof ONE / sizeof *ONE; i++) {
        put(ONE[i].name);
        said("", METHOD(effect, ONE[i].slot, ONE_AT)(effect, at, ONE[i].argument));
        get_value("  value", at, bytes);
        METHOD(effect, 20, BYTES_AT)(effect, at, saved, bytes);
    }
    said("SetFloat", METHOD(effect, 30, ONE_FLOAT_AT)(effect, at, -3.75f));
    get_value("  value", at, bytes);
    METHOD(effect, 20, BYTES_AT)(effect, at, saved, bytes);
    for (i = 0; i < sizeof MANY / sizeof *MANY; i++) {
        DWORD count = MANY[i].count;
        if (MANY[i].slot == 20) {
            count = count == 0 ? bytes : bytes - 4;
        }
        put(MANY[i].name);
        said("", METHOD(effect, MANY[i].slot, BYTES_AT)(effect, at, (void *)MANY[i].data, count));
        get_value("  value", at, bytes);
        METHOD(effect, 20, BYTES_AT)(effect, at, saved, bytes);
    }
    for (i = 0; i < sizeof WHOLE / sizeof *WHOLE; i++) {
        put(WHOLE[i].name);
        said("", METHOD(effect, WHOLE[i].slot, OUT_AT)(effect, at, float_in));
        get_value("  value", at, bytes);
        METHOD(effect, 20, BYTES_AT)(effect, at, saved, bytes);
    }
    {
        /* 色の形の値を入れてから、整数として読む。 */
        static const float COLOR[] = {0.25f, 0.5f, 1.5f, -1.0f};
        DWORD data[WORDS];
        said("SetValue color", METHOD(effect, 20, BYTES_AT)(effect, at, (void *)COLOR, bytes < 16 ? bytes : 16));
        clear_words(data);
        read_back("GetInt of color", METHOD(effect, 27, OUT_AT)(effect, at, data), data);
        METHOD(effect, 20, BYTES_AT)(effect, at, saved, bytes);
    }
}

/* テクスチャの代わりの偽の物。参照の増減を書く。 */
static DWORD WINAPI effect_texture_add_ref(void *self) {
    put(*((const char **)self + 1));
    put(" AddRef\r\n");
    return 2;
}

static DWORD WINAPI effect_texture_release(void *self) {
    put(*((const char **)self + 1));
    put(" Release\r\n");
    return 1;
}

static void *effect_texture_table[] = {(void *)shader_query, (void *)effect_texture_add_ref, (void *)effect_texture_release};
static const void *first_texture[] = {effect_texture_table, "  texture first"};
static const void *second_texture[] = {effect_texture_table, "  texture second"};

static void got_texture(D3DXHANDLE at) {
    void *found = (void *)0xccccccccu;
    said("GetTexture", METHOD(effect, 53, OUT_AT)(effect, at, &found));
    line("  which", found == NULL ? 0 : found == first_texture ? 1 : found == second_texture ? 2 : 3);
}

static void got_string(D3DXHANDLE at) {
    const char *found = NULL;
    said("GetString", METHOD(effect, 51, OUT_AT)(effect, at, &found));
    text("  string", found);
}

static void objects(D3DXHANDLE at, DWORD type, DWORD bytes) {
    static char changing[8] = "xyz";
    DWORD data[WORDS];
    void *found = NULL;
    clear_words(data);
    said("GetValue object", METHOD(effect, 21, BYTES_AT)(effect, at, data, bytes));
    line("  untouched", data[0] == 0xccccccccu);
    said("GetBool", METHOD(effect, 23, OUT_AT)(effect, at, data));
    said("GetFloat", METHOD(effect, 31, OUT_AT)(effect, at, data));
    said("SetInt", METHOD(effect, 26, ONE_AT)(effect, at, 1));
    if (type == 4) {
        got_string(at);
        said("SetString", METHOD(effect, 50, OUT_AT)(effect, at, changing));
        changing[0] = 'q';
        got_string(at);
        found = NULL;
        said("GetValue string", METHOD(effect, 21, BYTES_AT)(effect, at, &found, 4));
        text("  string", found);
    } else {
        got_string(at);
        said("SetString", METHOD(effect, 50, OUT_AT)(effect, at, changing));
    }
    if (type == 5) {
        got_texture(at);
        said("SetTexture first", METHOD(effect, 52, OUT_AT)(effect, at, (void *)first_texture));
        said("SetTexture first", METHOD(effect, 52, OUT_AT)(effect, at, (void *)first_texture));
        got_texture(at);
        said("SetTexture second", METHOD(effect, 52, OUT_AT)(effect, at, (void *)second_texture));
        found = first_texture;
        said("SetValue texture", METHOD(effect, 20, BYTES_AT)(effect, at, &found, 4));
        got_texture(at);
        found = NULL;
        said("GetValue texture", METHOD(effect, 21, BYTES_AT)(effect, at, &found, 4));
        line("  first", found == (void *)first_texture);
        said("SetTexture null", METHOD(effect, 52, OUT_AT)(effect, at, NULL));
        got_texture(at);
        said("SetTexture second", METHOD(effect, 52, OUT_AT)(effect, at, (void *)second_texture));
    } else {
        got_texture(at);
        said("SetTexture", METHOD(effect, 52, OUT_AT)(effect, at, NULL));
    }
}

static void techniques_of(void) {
    D3DXHANDLE second = ((D3DXHANDLE(WINAPI *)(void *, DWORD))(*(void ***)effect)[12])(effect, 1);
    D3DXHANDLE initial = METHOD(effect, 59, CURRENT_OF)(effect);
    D3DXHANDLE zero = ((D3DXHANDLE(WINAPI *)(void *, DWORD))(*(void ***)effect)[12])(effect, 0);
    void *found = NULL;
    line("initial is first", initial == zero);
    line("initial is null", initial == NULL);
    if (second != NULL) {
        said("SetTechnique second", METHOD(effect, 58, CHOOSE)(effect, second));
        line("current is second", METHOD(effect, 59, CURRENT_OF)(effect) == second);
    }
    said("SetTechnique null", METHOD(effect, 58, CHOOSE)(effect, NULL));
    line("current is null", METHOD(effect, 59, CURRENT_OF)(effect) == NULL);
    said("SetTechnique missing", METHOD(effect, 58, CHOOSE)(effect, "missing"));
    said("GetDevice", METHOD(effect, 68, DEVICE_OF)(effect, &found));
    line("device", found == (void *)&device);
}

/* どの名前でもない文字列、NULL のハンドル、要素より多い数と 0 個。 */
/* 0 個の読み書き。 */
static void empty_arrays(D3DXHANDLE at) {
    static const DWORD SLOTS[] = {24, 25, 28, 29, 37, 40, 41, 43, 47, 49};
    static const char *const NAMES[] = {"SetBoolArray 0", "GetBoolArray 0", "SetIntArray 0", "GetIntArray 0",
                                        "GetVectorArray 0", "SetMatrixArray 0", "GetMatrixArray 0",
                                        "GetMatrixPointerArray 0", "GetMatrixTransposeArray 0", "GetMatrixTransposePointerArray 0"};
    DWORD data[WORDS];
    DWORD i;
    for (i = 0; i < sizeof SLOTS / sizeof *SLOTS; i++) {
        clear_words(data);
        read_back(NAMES[i], METHOD(effect, SLOTS[i], BYTES_AT)(effect, at, data, 0), data);
    }
}

static void edges(void) {
    DWORD data[WORDS];
    static const char *const HANDLES[] = {"missing", NULL, "one", "v4a", "ma", "four"};
    DWORD i;
    for (i = 0; i < sizeof HANDLES / sizeof *HANDLES; i++) {
        D3DXHANDLE at = HANDLES[i];
        clear_words(data);
        said("SetFloat", METHOD(effect, 30, ONE_FLOAT_AT)(effect, at, 1.0f));
        read_back("GetFloat", METHOD(effect, 31, OUT_AT)(effect, at, data), data);
        clear_words(data);
        read_back("GetValue", METHOD(effect, 21, BYTES_AT)(effect, at, data, sizeof data), data);
        clear_words(data);
        read_back("GetFloatArray 0", METHOD(effect, 33, BYTES_AT)(effect, at, data, 0), data);
        said("SetFloatArray 0", METHOD(effect, 32, BYTES_AT)(effect, at, data, 0));
        empty_arrays(at);
        clear_words(data);
        read_back("GetVectorArray 3", METHOD(effect, 37, BYTES_AT)(effect, at, data, 3), data);
        said("SetVectorArray 0", METHOD(effect, 36, BYTES_AT)(effect, at, float_in, 0));
        clear_words(data);
        read_back("GetMatrixArray 3", METHOD(effect, 41, BYTES_AT)(effect, at, data, 3), data);
        said("SetTexture", METHOD(effect, 52, OUT_AT)(effect, at, NULL));
    }
}

static void exercised(const char *name, const DWORD *data, DWORD length_of) {
    struct {
        const char *creator;
        DWORD parameters, techniques, functions;
    } counts;
    void *errors = NULL;
    DWORD i;
    put(name);
    put("\r\n");
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, length_of, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return;
    }
    METHOD(effect, 3, EFFECT_DESC_OF)(effect, &counts);
    for (i = 0; i < counts.parameters; i++) {
        struct {
            const char *name, *semantic;
            DWORD class_of, type, rows, columns, elements, annotations, members, flags, bytes;
        } desc;
        D3DXHANDLE at = METHOD(effect, 8, CHILD_OF)(effect, NULL, i);
        METHOD(effect, 4, DESC_AT)(effect, at, &desc);
        put("parameter ");
        text("name", desc.name);
        words("shape", &desc.class_of, 9);
        if (desc.class_of == 4) {
            if (desc.type < 10) {
                objects(at, desc.type, desc.bytes);
            }
        } else {
            getters(at, desc.bytes);
            setters(at, desc.bytes);
        }
    }
    techniques_of();
    edges();
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    inputs();
    exercised("values", VALUES_EFFECT, sizeof VALUES_EFFECT);
    exercised("kinds", KINDS_EFFECT, sizeof KINDS_EFFECT);
    exercised("shaders", SHADERS_EFFECT, sizeof SHADERS_EFFECT);
    put("d3dxfxset: end\r\n");
    ExitProcess(42);
}
