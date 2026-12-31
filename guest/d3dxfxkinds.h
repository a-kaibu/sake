/* guest/d3dxfxconst.c の、置き場と定数の種類ごとの試し。 */
/* BOOL と整数の配列、サンプラーの配列のテクスチャの書き直し。 */
static void arrays(void) {
    static const DWORD flags[3] = {0, 1, 0}, counts[2] = {8, 9};
    if (!created("arrays", ARRAYS, sizeof ARRAYS))
        return;
    begin("Begin", 1);
    pass(0);
    write_words("many", flags, 3);
    plain("CommitChanges", 65);
    write_words("counts", counts, 2);
    plain("CommitChanges", 65);
    set_texture("tex2", 0);
    plain("CommitChanges", 65);
    set_texture("tex", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges same texture", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}

/* 整数と BOOL の定数、サンプラーの配列、描画の状態と同じ引数を使うシェーダー。 */
static void kinds(void) {
    static const DWORD seven = 7, no = 0;
    if (!created("kinds", KINDS, sizeof KINDS))
        return;
    every_pass();
    begin("Begin", 1);
    pass(0);
    write_floats("r", 1, 9.0f);
    plain("CommitChanges", 65);
    write_words("n1", &seven, 1);
    plain("CommitChanges", 65);
    write_words("one", &no, 1);
    plain("CommitChanges", 65);
    write_floats("bound", 1, 4.5f);
    plain("CommitChanges", 65);
    write_floats("step_by", 4, 2.0f);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges same texture", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}

/* 前処理の置き場が、定数の下、間、両側に来る形。 */
static void placed(const DWORD *data, DWORD bytes, const char *label) {
    if (!created(label, data, bytes))
        return;
    begin("Begin", 1);
    pass(0);
    write_floats("a", 4, 10.0f);
    plain("CommitChanges", 65);
    write_floats("b", 4, 20.0f);
    plain("CommitChanges", 65);
    write_floats("s", 1, 30.0f);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}
