/*
 * ID3DXEffect の OnLostDevice が持っているテクスチャに何を呼び、どれを手放すか。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。テクスチャは種類とプールと GetLevelDesc の答えを
 * 決められる手で作った表。効果の中身は実機で作ったもの (d3dxfxmoredata.h と d3dxfxpassdata.h)。
 */
#define D3DXFXPASS
#define D3DXFXRECORDED
#include "d3dxfx.c"

#include "d3dxfxmoredata.h"
#include "d3dxfxpassdata.h"

typedef HRESULT(WINAPI *OBJECT_SET)(void *, D3DXHANDLE, void *);
typedef HRESULT(WINAPI *OBJECT_OF)(void *, D3DXHANDLE, void *);
typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *EFFECT_PLAIN)(void *);
typedef D3DXHANDLE(WINAPI *ENDED)(void *);
typedef HRESULT(WINAPI *BLOCK)(void *, D3DXHANDLE);
typedef DWORD(WINAPI *COUNTED)(void *);

int _fltused = 1;

static DWORD recording;

static void fx_data(DWORD slot, const DWORD *a) {
    if (slot == 60 || slot == 61) { /* BeginStateBlock と EndStateBlock */
        recording = slot == 60;
    }
    if (slot == 70) { /* ValidateDevice */
        *(DWORD *)a[0] = 1;
    }
}

/* 状態のブロックを作る間に D3DX の渡す値は初期化していない中身なので、状態の番号だけを書く。 */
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

/* 先頭の二つの欄は d3dxsprite.c の Texture と同じで、残りの方法はその表のものを使う。 */
typedef struct {
    void **table;
    DWORD number;
    DWORD type;
    DWORD pool;
    DWORD answer;
    DWORD count;
} Pooled;

static void *pooled_table[22];

static void told(const Pooled *self, const char *name) {
    put("  pooled ");
    put_hex(self->number);
    put(" ");
    put(name);
    put("\r\n");
}

static HRESULT WINAPI pooled_query(Pooled *self, const void *iid, void **out_object) {
    (void)iid;
    told(self, "QueryInterface");
    *out_object = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI pooled_add_ref(Pooled *self) {
    self->count++;
    told(self, "AddRef");
    return self->count;
}
static DWORD WINAPI pooled_release(Pooled *self) {
    self->count--;
    told(self, "Release");
    return self->count;
}
static DWORD WINAPI pooled_type(Pooled *self) {
    told(self, "GetType");
    return self->type;
}
static DWORD WINAPI pooled_levels(Pooled *self) {
    told(self, "GetLevelCount");
    return 1;
}
static HRESULT WINAPI pooled_desc(Pooled *self, UINT level, DWORD *desc) {
    told(self, "GetLevelDesc");
    line("  level", level);
    if (self->answer != 0) {
        return (HRESULT)self->answer;
    }
    desc[0] = 21; /* A8R8G8B8 */
    desc[1] = self->type == 5 ? 1 : self->type == 4 ? 2 : 1;
    desc[2] = 0;
    desc[3] = self->pool;
    desc[4] = 16;
    desc[5] = 8;
    if (self->type != 4) {
        desc[6] = 16;
        desc[7] = 8;
    } else {
        desc[6] = 4;
    }
    return 0;
}

static Pooled pooled[8];

static void prepare(void) {
    static const DWORD kinds[8][3] = {
        /* 種類、プール、GetLevelDesc の答え */
        {3, 0, 0}, {3, 1, 0}, {3, 2, 0}, {3, 3, 0}, {5, 0, 0}, {4, 0, 0}, {0, 0, 0}, {3, 0, 0x8876086cu},
    };
    DWORD i;
    for (i = 0; i < 22; i++) {
        pooled_table[i] = texture_table[i];
    }
    pooled_table[0] = (void *)pooled_query;
    pooled_table[1] = (void *)pooled_add_ref;
    pooled_table[2] = (void *)pooled_release;
    pooled_table[10] = (void *)pooled_type;
    pooled_table[13] = (void *)pooled_levels;
    pooled_table[17] = (void *)pooled_desc;
    for (i = 0; i < 8; i++) {
        pooled[i].table = pooled_table;
        pooled[i].number = 0x10 + i;
        pooled[i].type = kinds[i][0];
        pooled[i].pool = kinds[i][1];
        pooled[i].answer = kinds[i][2];
        pooled[i].count = 1;
    }
}

static D3DXHANDLE named(const char *name) {
    return METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
}

static int created(const DWORD *data, DWORD bytes) {
    void *errors = NULL;
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    return effect != NULL;
}

static void set(const char *name, Pooled *texture) {
    put("set ");
    put(name);
    put(" ");
    put_hex(texture == NULL ? 0 : texture->number);
    put("\r\n");
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named(name), texture));
}

static void got(const char *name) {
    Pooled *found = (Pooled *)0x22222222;
    put("get ");
    put(name);
    put("\r\n");
    said("GetTexture", METHOD(effect, 53, OBJECT_OF)(effect, named(name), &found));
    line("got", found == NULL ? 0 : found->number);
    if (found != NULL) {
        METHOD(found, 2, COUNTED)(found);
    }
}

static void lost(const char *what) {
    put(what);
    put("\r\n");
    said("OnLostDevice", METHOD(effect, 69, EFFECT_PLAIN)(effect));
}

static void reset(void) {
    said("OnResetDevice", METHOD(effect, 70, EFFECT_PLAIN)(effect));
}

static void released(void) {
    line("Release", METHOD(effect, 2, COUNTED)(effect));
}

/* 種類とプールと GetLevelDesc の答えごと。 */
static void each_kind(void) {
    DWORD i;
    for (i = 0; i < 8; i++) {
        line("kind", i);
        if (!created(MORE_EFFECT, sizeof MORE_EFFECT)) {
            return;
        }
        set("t", &pooled[i]);
        lost("lost");
        got("t");
        lost("lost again");
        reset();
        got("t");
        released();
        line("count", pooled[i].count);
    }
}

/* 二つの引数が同じものか別のものを持つ。 */
static void two_parameters(void) {
    static const int pairs[3][2] = {{0, 0}, {0, 1}, {1, 4}};
    int i;
    for (i = 0; i < 3; i++) {
        line("pair", i);
        if (!created(PASS_STATES, sizeof PASS_STATES)) {
            return;
        }
        set("tex", &pooled[pairs[i][0]]);
        set("tex2", &pooled[pairs[i][1]]);
        lost("lost");
        got("tex");
        got("tex2");
        released();
        line("count 0", pooled[pairs[i][0]].count);
        line("count 1", pooled[pairs[i][1]].count);
    }
}

/* Begin とパスの途中。 */
static void inside_pass(void) {
    UINT passes = 0;
    if (!created(PASS_STATES, sizeof PASS_STATES)) {
        return;
    }
    set("tex", &pooled[0]);
    set("tex2", &pooled[1]);
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    lost("lost in pass");
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    got("tex");
    got("tex2");
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    released();
    line("count 0", pooled[0].count);
    line("count 1", pooled[1].count);
}

/* ブロックの記録がいつ手放され、適用が何を置くか。 */
static void block_orders(void) {
    D3DXHANDLE first, second, mixed;
    if (!created(MORE_EFFECT, sizeof MORE_EFFECT)) {
        return;
    }
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[4]);
    first = METHOD(effect, 74, ENDED)(effect);
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[5]);
    set("t", &pooled[1]);
    set("t", &pooled[6]);
    second = METHOD(effect, 74, ENDED)(effect);
    set("t", &pooled[0]);
    lost("lost with two blocks");
    got("t");
    set("t", &pooled[1]);
    said("ApplyParameterBlock first", METHOD(effect, 75, BLOCK)(effect, first));
    got("t");
    set("t", &pooled[2]);
    said("ApplyParameterBlock second", METHOD(effect, 75, BLOCK)(effect, second));
    got("t");
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[4]);
    mixed = METHOD(effect, 74, ENDED)(effect);
    said("DeleteParameterBlock first", METHOD(effect, 76, BLOCK)(effect, first));
    lost("lost after delete");
    said("DeleteParameterBlock mixed", METHOD(effect, 76, BLOCK)(effect, mixed));
    released();
    line("count 1", pooled[1].count);
    line("count 4", pooled[4].count);
}

/* 消した後のブロックの並びを、手放さないプールのテクスチャを持つ四つで見る。 */
static void block_list(void) {
    static const int kept[5] = {1, 2, 3, 7, 1};
    D3DXHANDLE made[5];
    int i;
    if (!created(MORE_EFFECT, sizeof MORE_EFFECT)) {
        return;
    }
    for (i = 0; i < 4; i++) {
        line("record", i);
        said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
        set("t", &pooled[kept[i]]);
        made[i] = METHOD(effect, 74, ENDED)(effect);
    }
    lost("lost with four");
    said("DeleteParameterBlock 1", METHOD(effect, 76, BLOCK)(effect, made[1]));
    lost("lost after delete 1");
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[kept[4]]);
    set("t", &pooled[2]);
    made[4] = METHOD(effect, 74, ENDED)(effect);
    lost("lost after another");
    said("DeleteParameterBlock 0", METHOD(effect, 76, BLOCK)(effect, made[0]));
    lost("lost after delete 0");
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[3]);
    lost("lost while recording with blocks");
    said("DeleteParameterBlock 2", METHOD(effect, 76, BLOCK)(effect, made[2]));
    lost("lost after delete while recording");
    made[1] = METHOD(effect, 74, ENDED)(effect);
    lost("lost after end");
    released();
}

/* Begin がやめた記録の持つテクスチャ。 */
static void stopped_recording(void) {
    UINT passes = 0;
    if (!created(MORE_EFFECT, sizeof MORE_EFFECT)) {
        return;
    }
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[4]);
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 1));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    lost("lost after stopped recording");
    released();
    line("count 4", pooled[4].count);
}

/* OnLostDevice で状態のブロックを返した後の Begin の中の呼び出し。 */
static void after_lost(void) {
    UINT passes = 0;
    if (!created(PASS_STATES, sizeof PASS_STATES)) {
        return;
    }
    set("tex", &pooled[0]);
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
    lost("lost before pass");
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 1));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    lost("lost in pass again");
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 1));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    released();
}

/* パラメーターブロックの持つテクスチャと、記録中の OnLostDevice。 */
static void blocks_of(void) {
    D3DXHANDLE block;
    if (!created(MORE_EFFECT, sizeof MORE_EFFECT)) {
        return;
    }
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[0]);
    block = METHOD(effect, 74, ENDED)(effect);
    set("t", &pooled[0]);
    lost("lost with block");
    got("t");
    said("ApplyParameterBlock", METHOD(effect, 75, BLOCK)(effect, block));
    got("t");
    lost("lost after apply");
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    set("t", &pooled[4]);
    lost("lost while recording");
    block = METHOD(effect, 74, ENDED)(effect);
    said("ApplyParameterBlock", METHOD(effect, 75, BLOCK)(effect, block));
    got("t");
    released();
    line("count 0", pooled[0].count);
    line("count 4", pooled[4].count);
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    prepare();
    put("d3dxfxlost: start\r\n");
    each_kind();
    two_parameters();
    inside_pass();
    blocks_of();
    block_orders();
    block_list();
    stopped_recording();
    after_lost();
    put("d3dxfxlost: end\r\n");
    ExitProcess(42);
}
