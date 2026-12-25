/* テクスチャの取り方を作る道具。guest/d3d11paint.h の後に読む。 */

/* 取り方を作って、画素シェーダーの 0 番の口に結び付ける。 */
static void *sampler(DWORD filter, DWORD u, DWORD v, float bias, DWORD anisotropy, float low, float high) {
    union {
        DWORD words[13];
        float reals[13];
    } desc = {{filter, u, v, 3, 0, anisotropy, 1, 0, 0, 0, 0, 0, 0}};
    void *made;
    desc.reals[4] = bias;
    desc.reals[7] = 0.25f;
    desc.reals[8] = 0.5f;
    desc.reals[9] = 0.75f;
    desc.reals[10] = 1.0f;
    desc.reals[11] = low;
    desc.reals[12] = high;
    made = state(DEVICE3_CREATE_SAMPLER_STATE, desc.words);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &made);
    return made;
}
