/* [`d3dxfxapply.c`] と [`d3dxfxconst.c`] の、効果を作って通す助け。 */
typedef struct {
    const char *name;
    const DWORD *words;
    DWORD bytes;
} Compiled;

static int created(const char *name, const DWORD *data, DWORD bytes) {
    void *errors = NULL;
    DWORD i;
    put(name);
    put("\r\n");
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return 0;
    }
    for (i = 0; i < 2; i++) {
        const char *const names[] = {"tex", "tex2"};
        D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, names[i]);
        if (at != NULL) {
            METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[i]);
        }
    }
    return 1;
}

static void release(void) {
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

/* テクニックの全てのパスを順に通す。 */
static void every_pass(void) {
    UINT count = begin("Begin", 1), i;
    for (i = 0; i < count; i++) {
        pass(i);
        plain("CommitChanges same", 65);
        plain("EndPass", 66);
    }
    plain("End", 67);
}

/* 引数の大きさいっぱいを書く。 */
static void set_whole(const char *name, float value, UINT bytes) {
    float words[4] = {value, value + 1.0f, value + 2.0f, value + 3.0f};
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 20, BYTES_AT)(effect, at, words, bytes);
}

static void set_texture(const char *name, int which) {
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[which]);
}
