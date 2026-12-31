/* [`d3dxfxsave.c`] と [`d3dxfxscope.c`] が使う、一つの効果の Begin と End の四回。 */

static void *created_effect(DWORD bytes) {
    void *effect = NULL, *errors = NULL;
    D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors);
    if (effect != NULL) {
        SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
        SLOT(OBJECT, effect, 52)(effect, "tex2", textures[1]);
    }
    return effect;
}

/* Begin と End の一回。`run` はパスを通すか、そうでなければ全ての値を書き換える。 */
static void round_of(void *effect, const char *name, int run) {
    UINT count = 0;
    give_all(0);
    outside(0);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, 0));
    if (run) {
        passes(effect, count);
    } else {
        give_all(1);
        outside(1);
    }
    line("End", SLOT(PLAIN, effect, 67)(effect));
    refs("refs");
    same_as(name, values[0], values[1]);
    outside_after("outside");
}

static void one(const char *name, const DWORD *words, DWORD bytes) {
    void *effect;
    put(name);
    put("\r\n");
    effect_data = words;
    if ((effect = created_effect(bytes)) == NULL) {
        return;
    }
    round_of(effect, "first", 0);
    round_of(effect, "passed", 1);
    round_of(effect, "again", 0);
    round_of(effect, "repassed", 1);
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
}
