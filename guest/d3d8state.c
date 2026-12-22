/*
 * Direct3D 8 の装置の状態の縦断シナリオ (d3d8)。描画の状態とテクスチャの段の状態の初めの値と据えた値、変換・材質・光・切り取りの面・
 * ビューポート・パレット、状態の塊 (番号で持つ)、頂点シェーダーと画素シェーダー (番号で持つ)、頂点の流れと番号のバッファを呼ぶ。
 *
 * 範囲の外の番号を据えると Windows は自らの配列の外を書くので、読むだけにする。
 */
#include "out.h"
#include "d3d8.h"

#define UNTOUCHED 0xCCCCCCCCu
#define ONE 0x3F800000u

static void *d3d;
static void *dev;
static HWND window;

/* `index` 番目の方法の答え。 */
static DWORD call1(DWORD slot, DWORD a) {
    return SLOT(CALL1, dev, slot)(dev, a);
}

static DWORD call2(DWORD slot, DWORD a, DWORD b) {
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

static DWORD call4(DWORD slot, DWORD a, DWORD b, DWORD c, DWORD d) {
    return SLOT(CALL4, dev, slot)(dev, a, b, c, d);
}

/* 描画の状態の全ての番号の値。八つずつ、読めなければ `x`。 */
static void render_states(const char *name) {
    DWORD i;
    for (i = 0; i < 256; i++) {
        DWORD value = UNTOUCHED;
        DWORD hr = call2(DEVICE8_GET_RENDER_STATE, i, (DWORD)&value);
        if (i % 8 == 0) {
            put(name);
            put(" ");
            put_hex(i);
        }
        put(" ");
        if (hr == 0) {
            put_hex(value);
        } else if (hr == 0x8876086Cu && value == UNTOUCHED) {
            put("x");
        } else {
            put("?");
            put_hex(hr);
        }
        if (i % 8 == 7) {
            put("\r\n");
        }
    }
}

static void stage_states(const char *name, DWORD stage) {
    DWORD i;
    put(name);
    put(" ");
    put_hex(stage);
    for (i = 0; i < 30; i++) {
        DWORD value = UNTOUCHED;
        DWORD hr = call3(DEVICE8_GET_TEXTURE_STAGE_STATE, stage, i, (DWORD)&value);
        put(" ");
        if (hr == 0) {
            put_hex(value);
        } else {
            put("?");
            put_hex(hr);
        }
    }
    put("\r\n");
}

static DWORD render_state(DWORD state) {
    DWORD value = UNTOUCHED;
    DWORD hr = call2(DEVICE8_GET_RENDER_STATE, state, (DWORD)&value);
    return hr == 0 ? value : hr;
}

static DWORD stage_state(DWORD stage, DWORD state) {
    DWORD value = UNTOUCHED;
    DWORD hr = call3(DEVICE8_GET_TEXTURE_STAGE_STATE, stage, state, (DWORD)&value);
    return hr == 0 ? value : hr;
}

static void fixed(void) {
    static const DWORD matrix[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static const DWORD twice[16] = {0x40000000u, 0, 0, 0, 0, 0x40000000u, 0, 0, 0, 0, 0x40000000u, 0, 0, 0, 0, ONE};
    static const DWORD shift[16] = {ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0x40A00000u, 0x40C00000u, 0x40E00000u, ONE};
    static const DWORD states[] = {0, 1, 2, 3, 4, 15, 16, 17, 23, 24, 255, 256, 257, 511, 512};
    DWORD words[32];
    DWORD i, hr, value;
    for (i = 0; i < sizeof states / sizeof states[0]; i++) {
        d3d_fill(words, 17, UNTOUCHED);
        hr = call2(DEVICE8_GET_TRANSFORM, states[i], (DWORD)words);
        put("transform.");
        put_hex(states[i]);
        d3d_words("", hr, words, 17);
    }
    line("transform.set", call2(DEVICE8_SET_TRANSFORM, 256, (DWORD)matrix));
    hr = call2(DEVICE8_GET_TRANSFORM, 256, (DWORD)words);
    d3d_words("transform.get", hr, words, 16);
    line("transform.view", call2(DEVICE8_SET_TRANSFORM, 2, (DWORD)twice));
    line("transform.multiply", call2(DEVICE8_MULTIPLY_TRANSFORM, 2, (DWORD)shift));
    hr = call2(DEVICE8_GET_TRANSFORM, 2, (DWORD)words);
    d3d_words("transform.get", hr, words, 16);

    d3d_fill(words, 18, UNTOUCHED);
    hr = call1(DEVICE8_GET_MATERIAL, (DWORD)words);
    d3d_words("material", hr, words, 18);
    for (i = 0; i < 17; i++) {
        words[i] = 0x3F000000u + i;
    }
    line("material.set", call1(DEVICE8_SET_MATERIAL, (DWORD)words));
    d3d_fill(words, 18, UNTOUCHED);
    hr = call1(DEVICE8_GET_MATERIAL, (DWORD)words);
    d3d_words("material.get", hr, words, 18);

    d3d_fill(words, 27, UNTOUCHED);
    hr = call2(DEVICE8_GET_LIGHT, 0, (DWORD)words);
    d3d_words("light", hr, words, 27);
    value = UNTOUCHED;
    hr = call2(DEVICE8_GET_LIGHT_ENABLE, 0, (DWORD)&value);
    d3d_words("light.enabled", hr, &value, 1);
    line("light.enable", call2(DEVICE8_LIGHT_ENABLE, 3, 1));
    d3d_fill(words, 27, UNTOUCHED);
    hr = call2(DEVICE8_GET_LIGHT, 3, (DWORD)words);
    d3d_words("light3", hr, words, 27);
    value = UNTOUCHED;
    hr = call2(DEVICE8_GET_LIGHT_ENABLE, 3, (DWORD)&value);
    d3d_words("light3.enabled", hr, &value, 1);
    line("light.disable", call2(DEVICE8_LIGHT_ENABLE, 3, 0));
    value = UNTOUCHED;
    hr = call2(DEVICE8_GET_LIGHT_ENABLE, 3, (DWORD)&value);
    d3d_words("light3.enabled", hr, &value, 1);
    for (i = 0; i <= 4; i++) {
        DWORD k;
        d3d_fill(words, 26, 0);
        words[0] = i;
        for (k = 1; k < 26; k++) {
            words[k] = 0x3E000000u + k;
        }
        line("light.set", call2(DEVICE8_SET_LIGHT, 5 + i, (DWORD)words));
        d3d_fill(words, 27, UNTOUCHED);
        hr = call2(DEVICE8_GET_LIGHT, 5 + i, (DWORD)words);
        d3d_words("light.get", hr, words, 27);
        value = UNTOUCHED;
        hr = call2(DEVICE8_GET_LIGHT_ENABLE, 5 + i, (DWORD)&value);
        d3d_words("light.enabled", hr, &value, 1);
    }

    for (i = 0; i < 7; i++) {
        d3d_fill(words, 5, UNTOUCHED);
        hr = call2(DEVICE8_GET_CLIP_PLANE, i, (DWORD)words);
        d3d_words("plane", hr, words, 5);
    }
    line("plane.set", call2(DEVICE8_SET_CLIP_PLANE, 1, (DWORD)matrix));
    line("plane.set6", call2(DEVICE8_SET_CLIP_PLANE, 6, (DWORD)matrix));
    hr = call2(DEVICE8_GET_CLIP_PLANE, 1, (DWORD)words);
    d3d_words("plane.get", hr, words, 4);
    d3d_fill(words, 3, UNTOUCHED);
    hr = call1(DEVICE8_GET_CLIP_STATUS, (DWORD)words);
    d3d_words("clipstatus", hr, words, 3);
    words[0] = 5;
    words[1] = 7;
    line("clipstatus.set", call1(DEVICE8_SET_CLIP_STATUS, (DWORD)words));
    hr = call1(DEVICE8_GET_CLIP_STATUS, (DWORD)words);
    d3d_words("clipstatus", hr, words, 2);

    {
        static const DWORD views[][6] = {
            {10, 20, 100, 50, 0, ONE},
            {0, 0, 320, 240, 0x3E800000u, 0x3F400000u},
            {0, 0, 321, 240, 0, ONE},
            {319, 239, 1, 1, 0, ONE},
            {320, 0, 1, 1, 0, ONE},
            {0, 0, 0, 0, 0, ONE},
            {0, 0, 10, 10, ONE, 0},
            {0, 0, 10, 10, 0xBF800000u, 0x40000000u},
            {0, 0, 320, 240, 0, ONE},
        };
        d3d_fill(words, 7, UNTOUCHED);
        hr = call1(DEVICE8_GET_VIEWPORT, (DWORD)words);
        d3d_words("viewport", hr, words, 7);
        for (i = 0; i < sizeof views / sizeof views[0]; i++) {
            line("viewport.set", call1(DEVICE8_SET_VIEWPORT, (DWORD)views[i]));
            hr = call1(DEVICE8_GET_VIEWPORT, (DWORD)words);
            d3d_words("viewport.get", hr, words, 6);
        }
    }
    value = UNTOUCHED;
    hr = call1(DEVICE8_GET_CURRENT_TEXTURE_PALETTE, (DWORD)&value);
    d3d_words("palette", hr, &value, 1);
    {
        static DWORD entries[256];
        for (i = 0; i < 256; i++) {
            entries[i] = 0xFF000000u + i;
        }
        line("palette.set", call2(DEVICE8_SET_PALETTE_ENTRIES, 3, (DWORD)entries));
        entries[7] = 0x80000007u;
        line("palette.set.alpha", call2(DEVICE8_SET_PALETTE_ENTRIES, 3, (DWORD)entries));
        d3d_fill(entries, 256, UNTOUCHED);
        hr = call2(DEVICE8_GET_PALETTE_ENTRIES, 3, (DWORD)entries);
        d3d_words("palette.get", hr, entries, 8);
        line("palette.current", call1(DEVICE8_SET_CURRENT_TEXTURE_PALETTE, 3));
        line("palette.current.unset", call1(DEVICE8_SET_CURRENT_TEXTURE_PALETTE, 9));
        value = UNTOUCHED;
        hr = call1(DEVICE8_GET_CURRENT_TEXTURE_PALETTE, (DWORD)&value);
        d3d_words("palette", hr, &value, 1);
    }
}

static void set_states(void) {
    static const DWORD states[] = {7, 8, 9, 10, 14, 15, 16, 19, 20, 22, 23, 24, 25, 26, 27, 28, 29, 30, 34, 35, 36, 37, 38, 40, 47, 48, 52, 53, 54, 55, 56, 57, 58, 59, 60, 128, 135, 136, 137, 139, 140, 141, 142, 143, 145, 146, 147, 148, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167, 168, 170, 171, 172, 173, 0, 1, 42, 100, 149, 169};
    static const DWORD values[] = {0, 1, 2, 5, 17, 0x100, 0xFFFFFFFFu};
    DWORD i, k;
    for (i = 0; i < sizeof states / sizeof states[0]; i++) {
        DWORD kept = render_state(states[i]);
        put("rs ");
        put_hex(states[i]);
        for (k = 0; k < sizeof values / sizeof values[0]; k++) {
            DWORD hr = call2(DEVICE8_SET_RENDER_STATE, states[i], values[k]);
            put(" ");
            put_hex(hr);
            put(",");
            put_hex(render_state(states[i]));
        }
        put("\r\n");
        call2(DEVICE8_SET_RENDER_STATE, states[i], kept);
    }
    for (i = 0; i < 30; i++) {
        DWORD kept = stage_state(1, i);
        put("tss ");
        put_hex(i);
        for (k = 0; k < sizeof values / sizeof values[0]; k++) {
            DWORD hr = call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 1, i, values[k]);
            put(" ");
            put_hex(hr);
            put(",");
            put_hex(stage_state(1, i));
        }
        put("\r\n");
        call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 1, i, kept);
    }
}

static void blocks(void) {
    DWORD block[4] = {UNTOUCHED, UNTOUCHED, UNTOUCHED, UNTOUCHED};
    DWORD token = UNTOUCHED;
    DWORD i, hr;
    for (i = 0; i <= 3; i++) {
        token = UNTOUCHED;
        hr = call2(DEVICE8_CREATE_STATE_BLOCK, i, (DWORD)&token);
        d3d_words("block.create", hr, &token, 1);
        if (hr == 0) {
            block[i] = token;
        }
    }
    line("dev.refs", d3d8_count(dev));
    /* 種類ごとに、どの描画の状態が戻るか。塊を作った後で全ての状態を変え、当てて、戻った番号を並べる。 */
    for (i = 1; i <= 3; i++) {
        DWORD before[174];
        DWORD state;
        for (state = 7; state < 174; state++) {
            before[state] = render_state(state);
        }
        for (state = 7; state < 174; state++) {
            if (before[state] != 0x8876086Cu && before[state] != 0xBAADCAFEu) {
                call2(DEVICE8_SET_RENDER_STATE, state, before[state] ^ 1u);
            }
        }
        line("block.apply", call1(DEVICE8_APPLY_STATE_BLOCK, block[i]));
        put("block.kept");
        for (state = 7; state < 174; state++) {
            DWORD now = render_state(state);
            if (before[state] != 0x8876086Cu && before[state] != 0xBAADCAFEu && now != before[state]) {
                put(" ");
                put_hex(state);
            }
            if (now != before[state]) {
                call2(DEVICE8_SET_RENDER_STATE, state, before[state]);
            }
        }
        put("\r\n");
        {
            DWORD tss[30];
            for (state = 1; state < 29; state++) {
                tss[state] = stage_state(0, state);
                if (tss[state] != 0xBAADCAFEu) {
                    call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, state, tss[state] ^ 1u);
                }
            }
            call1(DEVICE8_APPLY_STATE_BLOCK, block[i]);
            put("block.stage.kept");
            for (state = 1; state < 29; state++) {
                if (stage_state(0, state) != tss[state]) {
                    put(" ");
                    put_hex(state);
                    call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, state, tss[state]);
                }
            }
            put("\r\n");
        }
    }
    line("record.end", call1(DEVICE8_END_STATE_BLOCK, (DWORD)&token));
    line("record.begin", SLOT(CALL0, dev, DEVICE8_BEGIN_STATE_BLOCK)(dev));
    line("record.begin2", SLOT(CALL0, dev, DEVICE8_BEGIN_STATE_BLOCK)(dev));
    line("record.set", call2(DEVICE8_SET_RENDER_STATE, 60, 0x12345678u));
    line("record.stage", call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 2, 13, 3));
    line("record.now", render_state(60));
    line("record.apply", call1(DEVICE8_APPLY_STATE_BLOCK, block[1]));
    line("record.capture", call1(DEVICE8_CAPTURE_STATE_BLOCK, block[1]));
    hr = call2(DEVICE8_CREATE_STATE_BLOCK, 1, (DWORD)&i);
    line("record.create", hr);
    token = UNTOUCHED;
    hr = call1(DEVICE8_END_STATE_BLOCK, (DWORD)&token);
    d3d_words("record.end", hr, &token, 1);
    line("record.now", render_state(60));
    line("record.applied", call1(DEVICE8_APPLY_STATE_BLOCK, token));
    line("record.now", render_state(60));
    line("record.stage", stage_state(2, 13));
    call2(DEVICE8_SET_RENDER_STATE, 60, 0x11112222u);
    line("record.captured", call1(DEVICE8_CAPTURE_STATE_BLOCK, token));
    call2(DEVICE8_SET_RENDER_STATE, 60, 0);
    line("record.applied", call1(DEVICE8_APPLY_STATE_BLOCK, token));
    line("record.now", render_state(60));
    line("block.delete", call1(DEVICE8_DELETE_STATE_BLOCK, token));
    line("block.delete.first", call1(DEVICE8_DELETE_STATE_BLOCK, block[1]));
    hr = call2(DEVICE8_CREATE_STATE_BLOCK, 1, (DWORD)&token);
    d3d_words("block.again", hr, &token, 1);
    hr = call2(DEVICE8_CREATE_STATE_BLOCK, 2, (DWORD)&token);
    d3d_words("block.again", hr, &token, 1);
    hr = call2(DEVICE8_CREATE_STATE_BLOCK, 3, (DWORD)&token);
    d3d_words("block.again", hr, &token, 1);
}

/* 塊に入る、状態の番号の無い物。`now` が 0 なら初めの値、1 なら別の値を据える。 */
static void set_objects(DWORD now, void *vb, void *ib, void *tex) {
    static DWORD words[26];
    static const DWORD views[2][6] = {{0, 0, 320, 240, 0, ONE}, {1, 2, 30, 40, 0, ONE}};
    DWORD i;
    for (i = 0; i < 26; i++) {
        words[i] = 0x3F000000u + now;
    }
    call1(DEVICE8_SET_VIEWPORT, (DWORD)views[now]);
    call1(DEVICE8_SET_MATERIAL, (DWORD)words);
    call2(DEVICE8_SET_TRANSFORM, 3, (DWORD)words);
    call2(DEVICE8_SET_CLIP_PLANE, 2, (DWORD)words);
    call2(DEVICE8_SET_TEXTURE, 1, (DWORD)(now ? tex : NULL));
    call3(DEVICE8_SET_STREAM_SOURCE, 1, (DWORD)vb, 16 + now);
    call2(DEVICE8_SET_INDICES, (DWORD)ib, now);
    call1(DEVICE8_SET_VERTEX_SHADER, now ? 0x42 : 0x142);
    call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 9, (DWORD)words, 1);
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 5, (DWORD)words, 1);
    call1(DEVICE8_SET_CURRENT_TEXTURE_PALETTE, 3 + now);
    words[0] = 3;
    call2(DEVICE8_SET_LIGHT, 0, (DWORD)words);
    call2(DEVICE8_LIGHT_ENABLE, 0, now);
}

/* `set_objects` の順の、今の値の初めの語。 */
static void get_objects(const char *name) {
    static DWORD words[26];
    DWORD got[13];
    DWORD extra = 0;
    void *object = NULL;
    call1(DEVICE8_GET_VIEWPORT, (DWORD)words);
    got[0] = words[2];
    call1(DEVICE8_GET_MATERIAL, (DWORD)words);
    got[1] = words[0];
    call2(DEVICE8_GET_TRANSFORM, 3, (DWORD)words);
    got[2] = words[0];
    call2(DEVICE8_GET_CLIP_PLANE, 2, (DWORD)words);
    got[3] = words[0];
    call2(DEVICE8_GET_TEXTURE, 1, (DWORD)&object);
    got[4] = object != NULL;
    if (object != NULL) {
        SLOT(CALL0, object, TEXTURE8_RELEASE)(object);
    }
    call3(DEVICE8_GET_STREAM_SOURCE, 1, (DWORD)&object, (DWORD)&extra);
    got[5] = extra;
    if (object != NULL) {
        SLOT(CALL0, object, VERTEXBUFFER8_RELEASE)(object);
    }
    call2(DEVICE8_GET_INDICES, (DWORD)&object, (DWORD)&extra);
    got[6] = extra;
    if (object != NULL) {
        SLOT(CALL0, object, INDEXBUFFER8_RELEASE)(object);
    }
    call1(DEVICE8_GET_VERTEX_SHADER, (DWORD)&got[7]);
    call3(DEVICE8_GET_VERTEX_SHADER_CONSTANT, 9, (DWORD)words, 1);
    got[8] = words[0];
    call3(DEVICE8_GET_PIXEL_SHADER_CONSTANT, 5, (DWORD)words, 1);
    got[9] = words[0];
    call1(DEVICE8_GET_CURRENT_TEXTURE_PALETTE, (DWORD)&got[10]);
    call2(DEVICE8_GET_LIGHT, 0, (DWORD)words);
    got[11] = words[1];
    call2(DEVICE8_GET_LIGHT_ENABLE, 0, (DWORD)&got[12]);
    d3d_words(name, 0, got, 13);
}

/* 塊の種類ごとに、番号の無い物のどれが戻るか。記録した塊は触った物だけを戻す。 */
static void object_blocks(void) {
    void *vb = NULL;
    void *ib = NULL;
    void *tex = NULL;
    DWORD i, token;
    static const DWORD entries[256];
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 100, 0, 0, 1, (DWORD)&vb);
    SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, 100, 0, 101, 1, (DWORD)&ib);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 1, 0, 21, 1, (DWORD)&tex);
    call2(DEVICE8_SET_PALETTE_ENTRIES, 3, (DWORD)entries);
    call2(DEVICE8_SET_PALETTE_ENTRIES, 4, (DWORD)entries);
    for (i = 1; i <= 3; i++) {
        set_objects(0, vb, ib, tex);
        token = 0;
        line("objects.create", call2(DEVICE8_CREATE_STATE_BLOCK, i, (DWORD)&token));
        set_objects(1, vb, ib, tex);
        get_objects("objects.changed");
        line("objects.apply", call1(DEVICE8_APPLY_STATE_BLOCK, token));
        get_objects("objects.applied");
        call1(DEVICE8_DELETE_STATE_BLOCK, token);
    }
    set_objects(0, vb, ib, tex);
    SLOT(CALL0, dev, DEVICE8_BEGIN_STATE_BLOCK)(dev);
    set_objects(1, vb, ib, tex);
    get_objects("objects.recording");
    line("objects.end", call1(DEVICE8_END_STATE_BLOCK, (DWORD)&token));
    line("tex.release", SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex));
    line("dev.refs", d3d8_count(dev));
    line("objects.apply", call1(DEVICE8_APPLY_STATE_BLOCK, token));
    get_objects("objects.applied");
    call2(DEVICE8_SET_TEXTURE, 1, 0);
    line("objects.delete", call1(DEVICE8_DELETE_STATE_BLOCK, token));
    call3(DEVICE8_SET_STREAM_SOURCE, 1, 0, 0);
    call2(DEVICE8_SET_INDICES, 0, 0);
    d3d_release("vb.release", vb);
    d3d_release("ib.release", ib);
    line("dev.refs", d3d8_count(dev));
}

static void streams(void) {
    void *vb = NULL;
    void *ib = NULL;
    void *tex = NULL;
    void *got = NULL;
    DWORD stride = UNTOUCHED;
    DWORD hr, i;
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 100, 0, 0, 1, (DWORD)&vb);
    SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, 100, 0, 101, 1, (DWORD)&ib);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 1, 0, 21, 1, (DWORD)&tex);
    hr = call3(DEVICE8_GET_STREAM_SOURCE, 0, (DWORD)&got, (DWORD)&stride);
    d3d_words("stream.none", hr, &stride, 1);
    line("stream.none.out", got == NULL);
    line("dev.refs", d3d8_count(dev));
    line("stream.set", call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, 20));
    line("vb.refs", d3d8_count(vb));
    line("dev.refs", d3d8_count(dev));
    hr = call3(DEVICE8_GET_STREAM_SOURCE, 0, (DWORD)&got, (DWORD)&stride);
    d3d_words("stream.get", hr, &stride, 1);
    line("stream.same", got == vb);
    d3d_release("stream.release", got);
    for (i = 1; i < 16; i++) {
        line("stream.high", call3(DEVICE8_SET_STREAM_SOURCE, i, 0, 0));
    }
    line("stream.wide", call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, 256));
    line("stream.widest", call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, 255));
    line("vb.release", SLOT(CALL0, vb, VERTEXBUFFER8_RELEASE)(vb));
    line("dev.refs", d3d8_count(dev));
    hr = call3(DEVICE8_GET_STREAM_SOURCE, 0, (DWORD)&got, (DWORD)&stride);
    d3d_words("stream.kept", hr, &stride, 1);
    line("stream.kept.same", got == vb);
    d3d_release("stream.kept.release", got);
    line("stream.unset", call3(DEVICE8_SET_STREAM_SOURCE, 0, 0, 12));
    hr = call3(DEVICE8_GET_STREAM_SOURCE, 0, (DWORD)&got, (DWORD)&stride);
    d3d_words("stream.gone", hr, &stride, 1);
    line("dev.refs", d3d8_count(dev));

    stride = UNTOUCHED;
    hr = call2(DEVICE8_GET_INDICES, (DWORD)&got, (DWORD)&stride);
    d3d_words("indices.none", hr, &stride, 1);
    line("indices.set", call2(DEVICE8_SET_INDICES, (DWORD)ib, 7));
    hr = call2(DEVICE8_GET_INDICES, (DWORD)&got, (DWORD)&stride);
    d3d_words("indices.get", hr, &stride, 1);
    line("indices.same", got == ib);
    d3d_release("indices.release", got);
    line("indices.unset", call2(DEVICE8_SET_INDICES, 0, 9));
    hr = call2(DEVICE8_GET_INDICES, (DWORD)&got, (DWORD)&stride);
    d3d_words("indices.get", hr, &stride, 1);
    d3d_release("ib.release", ib);

    got = (void *)UNTOUCHED;
    line("texture.none", call2(DEVICE8_GET_TEXTURE, 0, (DWORD)&got));
    line("texture.none.out", got == NULL);
    line("texture.set", call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex));
    line("tex.refs", d3d8_count(tex));
    line("texture.get", call2(DEVICE8_GET_TEXTURE, 0, (DWORD)&got));
    line("texture.same", got == tex);
    d3d_release("texture.release", got);
    line("texture.set7", call2(DEVICE8_SET_TEXTURE, 7, (DWORD)tex));
    line("tex.release", SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex));
    line("dev.refs", d3d8_count(dev));
    line("texture.unset", call2(DEVICE8_SET_TEXTURE, 0, 0));
    line("dev.refs", d3d8_count(dev));
    line("texture.unset7", call2(DEVICE8_SET_TEXTURE, 7, 0));
    line("dev.refs", d3d8_count(dev));
}

/* 番号 `handle` の頂点か画素のシェーダーの語を、大きさを問うてから取る。 */
static void shader_words(const char *name, DWORD slot, DWORD handle) {
    DWORD words[40];
    DWORD size = UNTOUCHED;
    DWORD hr = call3(slot, handle, 0, (DWORD)&size);
    d3d_words(name, hr, &size, 1);
    size = 4;
    d3d_fill(words, 40, UNTOUCHED);
    hr = call3(slot, handle, (DWORD)words, (DWORD)&size);
    d3d_words(" small", hr, &size, 1);
    size = sizeof words;
    hr = call3(slot, handle, (DWORD)words, (DWORD)&size);
    d3d_words(" size", hr, &size, 1);
    d3d_words(" words", hr, words, hr == 0 && size <= sizeof words ? size / 4 + 1 : 1);
}

static void shaders(void) {
    /* 流れ 0、v0 = FLOAT3、v5 = D3DCOLOR。 */
    static const DWORD declaration[] = {0x20000000u, 0x40020000u, 0x40040005u, 0xFFFFFFFFu};
    /* 流れ 0、定数 c4 に一つ、v0 = FLOAT3。 */
    static const DWORD constants[] = {0x20000000u, 0x82000004u, ONE, 0x40000000u, 0x40400000u, 0x40800000u, 0x40020000u, 0xFFFFFFFFu};
    static const DWORD bad_type[] = {0x20000000u, 0x400F0000u, 0xFFFFFFFFu};
    static const DWORD bad_token[] = {0xE0000000u, 0xFFFFFFFFu};
    static const DWORD no_stream[] = {0x40020000u, 0xFFFFFFFFu};
    static const DWORD empty[] = {0xFFFFFFFFu};
    /* vs_1_1: m4x4 oPos, v0, c0 / mov oD0, v5。 */
    static const DWORD code[] = {0xFFFE0101u, 0x14, 0xC00F0000u, 0x90E40000u, 0xA0E40000u, 0x01, 0xD00F0000u, 0x90E40005u, 0xFFFFu};
    static const DWORD code10[] = {0xFFFE0100u, 0x01, 0xC00F0000u, 0x90E40000u, 0xFFFFu};
    static const DWORD code20[] = {0xFFFE0200u, 0x01, 0xC00F0000u, 0x90E40000u, 0xFFFFu};
    static const DWORD no_position[] = {0xFFFE0101u, 0x01, 0xD00F0000u, 0x90E40005u, 0xFFFFu};
    /* ps_1_1: mov r0, v0。 */
    static const DWORD pixel[] = {0xFFFF0101u, 0x01, 0x800F0000u, 0x90E40000u, 0xFFFFu};
    static const DWORD pixel14[] = {0xFFFF0104u, 0x01, 0x800F0000u, 0x90E40000u, 0xFFFFu};
    static const DWORD pixel20[] = {0xFFFF0200u, 0x01, 0x800F0800u, 0x90E40000u, 0xFFFFu};
    static const struct {
        const char *name;
        const DWORD *declaration;
        const DWORD *code;
        DWORD usage;
    } made[] = {
        {"vs.plain", declaration, code, 0},
        {"vs.fixed", declaration, NULL, 0},
        {"vs.constants", constants, code, 0},
        {"vs.software", declaration, code, 0x10},
        {"vs.usage", declaration, code, 1},
        {"vs.type", bad_type, code, 0},
        {"vs.token", bad_token, code, 0},
        {"vs.nostream", no_stream, code, 0},
        {"vs.empty", empty, code, 0},
        {"vs.empty.fixed", empty, NULL, 0},
        {"vs.10", declaration, code10, 0},
        {"vs.20", declaration, code20, 0},
        {"vs.noposition", declaration, no_position, 0},
        {"vs.pixel", declaration, pixel, 0},
    };
    static const DWORD fvfs[] = {0, 0x44, 0x142, 0x144, 0x152, 0x112, 0x1C4, 0x2, 0x4, 0x6, 0x8, 0xA, 0xC, 0xE, 0x10, 0x40, 0x900, 0xF00, 0x4002, 0x10002, 0x1000, 0x8002};
    static const DWORD floats[8] = {ONE, 2, 3, 4, 5, 6, 7, 8};
    DWORD handles[16];
    DWORD got[8];
    DWORD value, i, hr;
    value = UNTOUCHED;
    hr = call1(DEVICE8_GET_VERTEX_SHADER, (DWORD)&value);
    d3d_words("vs.current", hr, &value, 1);
    value = UNTOUCHED;
    hr = call1(DEVICE8_GET_PIXEL_SHADER, (DWORD)&value);
    d3d_words("ps.current", hr, &value, 1);
    for (i = 0; i < sizeof made / sizeof made[0]; i++) {
        handles[i] = UNTOUCHED;
        hr = call4(DEVICE8_CREATE_VERTEX_SHADER, (DWORD)made[i].declaration, (DWORD)made[i].code, (DWORD)&handles[i], made[i].usage);
        d3d_words(made[i].name, hr, &handles[i], 1);
    }
    line("dev.refs", d3d8_count(dev));
    shader_words("vs.declaration", DEVICE8_GET_VERTEX_SHADER_DECLARATION, handles[0]);
    shader_words("vs.function", DEVICE8_GET_VERTEX_SHADER_FUNCTION, handles[0]);
    shader_words("vs.fixed.declaration", DEVICE8_GET_VERTEX_SHADER_DECLARATION, handles[1]);
    shader_words("vs.fixed.function", DEVICE8_GET_VERTEX_SHADER_FUNCTION, handles[1]);
    shader_words("vs.fvf.declaration", DEVICE8_GET_VERTEX_SHADER_DECLARATION, 0x44);
    shader_words("vs.constants.declaration", DEVICE8_GET_VERTEX_SHADER_DECLARATION, handles[2]);
    for (i = 0; i < 3; i++) {
        line("vs.set", call1(DEVICE8_SET_VERTEX_SHADER, handles[i]));
        value = UNTOUCHED;
        hr = call1(DEVICE8_GET_VERTEX_SHADER, (DWORD)&value);
        d3d_words("vs.current", hr, &value, 1);
    }
    d3d_fill(got, 8, UNTOUCHED);
    hr = call3(DEVICE8_GET_VERTEX_SHADER_CONSTANT, 4, (DWORD)got, 1);
    d3d_words("vs.constant4", hr, got, 5);
    for (i = 0; i < sizeof fvfs / sizeof fvfs[0]; i++) {
        put("fvf.");
        put_hex(fvfs[i]);
        hr = call1(DEVICE8_SET_VERTEX_SHADER, fvfs[i]);
        value = UNTOUCHED;
        call1(DEVICE8_GET_VERTEX_SHADER, (DWORD)&value);
        d3d_words("", hr, &value, 1);
    }
    line("vs.set.wrong", call1(DEVICE8_SET_VERTEX_SHADER, 0x12345679u));
    line("vs.set.first", call1(DEVICE8_SET_VERTEX_SHADER, handles[0]));
    line("vs.delete.current", call1(DEVICE8_DELETE_VERTEX_SHADER, handles[0]));
    value = UNTOUCHED;
    hr = call1(DEVICE8_GET_VERTEX_SHADER, (DWORD)&value);
    d3d_words("vs.current", hr, &value, 1);
    line("vs.delete.again", call1(DEVICE8_DELETE_VERTEX_SHADER, handles[0]));
    line("vs.delete.fvf", call1(DEVICE8_DELETE_VERTEX_SHADER, 0x44));
    line("vs.delete.zero", call1(DEVICE8_DELETE_VERTEX_SHADER, 0));
    line("vs.set.deleted", call1(DEVICE8_SET_VERTEX_SHADER, handles[0]));
    hr = call4(DEVICE8_CREATE_VERTEX_SHADER, (DWORD)declaration, (DWORD)code, (DWORD)&value, 0);
    d3d_words("vs.reuse", hr, &value, 1);
    hr = call4(DEVICE8_CREATE_VERTEX_SHADER, (DWORD)declaration, (DWORD)code, (DWORD)&value, 0);
    d3d_words("vs.reuse", hr, &value, 1);
    line("vs.constant.set", call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 94, (DWORD)floats, 2));
    line("vs.constant.past", call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 95, (DWORD)floats, 2));
    line("vs.constant.past96", call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 96, (DWORD)floats, 1));
    line("vs.constant.zero", call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 0, (DWORD)floats, 0));
    d3d_fill(got, 8, UNTOUCHED);
    hr = call3(DEVICE8_GET_VERTEX_SHADER_CONSTANT, 94, (DWORD)got, 2);
    d3d_words("vs.constant.get", hr, got, 8);
    line("vs.constant.get.past", call3(DEVICE8_GET_VERTEX_SHADER_CONSTANT, 95, (DWORD)got, 2));

    {
        static const struct {
            const char *name;
            const DWORD *code;
        } pixels[] = {{"ps.11", pixel}, {"ps.14", pixel14}, {"ps.20", pixel20}, {"ps.vertex", code}, {"ps.11.again", pixel}};
        DWORD ps[5];
        for (i = 0; i < 5; i++) {
            ps[i] = UNTOUCHED;
            hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)pixels[i].code, (DWORD)&ps[i]);
            d3d_words(pixels[i].name, hr, &ps[i], 1);
        }
        line("ps.null", call2(DEVICE8_CREATE_PIXEL_SHADER, 0, (DWORD)&value));
        shader_words("ps.function", DEVICE8_GET_PIXEL_SHADER_FUNCTION, ps[0]);
        line("ps.set", call1(DEVICE8_SET_PIXEL_SHADER, ps[0]));
        value = UNTOUCHED;
        hr = call1(DEVICE8_GET_PIXEL_SHADER, (DWORD)&value);
        d3d_words("ps.current", hr, &value, 1);
        line("ps.set.wrong", call1(DEVICE8_SET_PIXEL_SHADER, 0x12345678u));
        line("ps.set.vertex", call1(DEVICE8_SET_PIXEL_SHADER, handles[1]));
        line("ps.delete.current", call1(DEVICE8_DELETE_PIXEL_SHADER, ps[0]));
        value = UNTOUCHED;
        hr = call1(DEVICE8_GET_PIXEL_SHADER, (DWORD)&value);
        d3d_words("ps.current", hr, &value, 1);
        line("ps.set.none", call1(DEVICE8_SET_PIXEL_SHADER, 0));
        line("ps.delete.again", call1(DEVICE8_DELETE_PIXEL_SHADER, ps[0]));
        line("ps.delete.zero", call1(DEVICE8_DELETE_PIXEL_SHADER, 0));
        line("ps.constant.set", call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 6, (DWORD)floats, 2));
        line("ps.constant.past", call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 7, (DWORD)floats, 2));
        d3d_fill(got, 8, UNTOUCHED);
        hr = call3(DEVICE8_GET_PIXEL_SHADER_CONSTANT, 6, (DWORD)got, 2);
        d3d_words("ps.constant.get", hr, got, 8);
    }
    line("dev.refs", d3d8_count(dev));
}

static void others(void) {
    DWORD words[8];
    DWORD hr, i;
    for (i = 0; i < 8; i++) {
        d3d_fill(words, 8, UNTOUCHED);
        hr = call3(DEVICE8_GET_INFO, i, (DWORD)words, 32);
        d3d_words("info", hr, words, 1);
    }
    d3d_fill(words, 1, UNTOUCHED);
    hr = call1(DEVICE8_VALIDATE_DEVICE, (DWORD)words);
    d3d_words("validate", hr, words, 1);
    line("cursor.show", call1(DEVICE8_SHOW_CURSOR, 1));
    line("cursor.show", call1(DEVICE8_SHOW_CURSOR, 0));
    line("cursor.none", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, 0));
    line("patch.delete", call1(DEVICE8_DELETE_PATCH, 1));
    line("textures.any", SLOT(CALL0, dev, DEVICE8_GET_AVAILABLE_TEXTURE_MEM)(dev) != 0);
    {
        static WORD ramp[768];
        static WORD back[768];
        for (i = 0; i < 768; i++) {
            back[i] = 0xCCCC;
        }
        SLOT(CALL1, dev, DEVICE8_GET_GAMMA_RAMP)(dev, (DWORD)back);
        words[0] = back[0];
        words[1] = back[1];
        words[2] = back[255];
        words[3] = back[256];
        words[4] = back[767];
        d3d_words("gamma", 0, words, 5);
        for (i = 0; i < 768; i++) {
            ramp[i] = (WORD)(i * 7);
        }
        SLOT(CALL2, dev, DEVICE8_SET_GAMMA_RAMP)(dev, 0, (DWORD)ramp);
        SLOT(CALL1, dev, DEVICE8_GET_GAMMA_RAMP)(dev, (DWORD)back);
        words[0] = back[0];
        words[1] = back[1];
        words[2] = back[255];
        words[3] = back[256];
        words[4] = back[767];
        d3d_words("gamma.set", 0, words, 5);
    }
}

void entry(void) {
    static const DWORD behaviors[] = {0x20, 0x40, 0x80};
    WNDCLASSA wc;
    HINSTANCE instance;
    DWORD words[PRESENT8_WORDS];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8state: start\r\n");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD3d8state";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d8state", "d3d8state", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    for (i = 0; i < 3; i++) {
        d3d_fill(words, PRESENT8_WORDS, 0);
        words[0] = 320;
        words[1] = 240;
        words[2] = D3DFMT_X8R8G8B8;
        words[3] = 1;
        words[5] = 1;
        words[6] = (DWORD)window;
        words[7] = 1;
        words[8] = i == 0;
        words[9] = 80;
        if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, behaviors[i], (DWORD)words, (DWORD)&dev) != 0) {
            line("device.failed", i);
            continue;
        }
        line("behavior", behaviors[i]);
        render_states("render");
        if (i == 0) {
            stage_states("stage", 0);
            stage_states("stage", 1);
            stage_states("stage", 7);
            fixed();
            set_states();
            blocks();
            streams();
            object_blocks();
            shaders();
            others();
        }
        d3d_release("dev.release", dev);
    }
    d3d_release("d3d.release", d3d);
    put("d3d8state: end\r\n");
    ExitProcess(42);
}
