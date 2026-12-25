/*
 * Direct3D 9 の装置の状態と場面の規則 (d3d9)。体験版 47d8 の装置で、描画の状態・テクスチャの段・標本の取り方の最初の値と
 * 設定の答え、SetTexture・SetStreamSource・SetFVF の参照の数、BeginScene・EndScene・Present の順、GetRasterStatus。
 */
#include "d3d9target.h"
#include "input.h"

IMPORT void WINAPI Sleep(DWORD milliseconds);

static DWORD render_get(DWORD state, DWORD *value) {
    *value = 0xCCCCCCCCu;
    return SLOT(CALL2, dev, DEVICE9_GET_RENDER_STATE)(dev, state, (DWORD)value);
}

static DWORD stage_get(DWORD stage, DWORD state, DWORD *value) {
    *value = 0xCCCCCCCCu;
    return SLOT(CALL3, dev, DEVICE9_GET_TEXTURE_STAGE_STATE)(dev, stage, state, (DWORD)value);
}

static DWORD sampler_get(DWORD sampler, DWORD state, DWORD *value) {
    *value = 0xCCCCCCCCu;
    return SLOT(CALL3, dev, DEVICE9_GET_SAMPLER_STATE)(dev, sampler, state, (DWORD)value);
}

static void one(const char *name, DWORD index, DWORD hr, DWORD value) {
    put(name);
    put_hex(index);
    put("=");
    put_hex(hr);
    put(",");
    put_hex(value);
    put("\r\n");
}

static void defaults(void) {
    DWORD i, k, value, hr;
    for (i = 0; i < 212; i++) {
        hr = render_get(i, &value);
        one("render.", i, hr, value);
    }
    for (k = 0; k < 8; k++) {
        for (i = 0; i < 34; i++) {
            hr = stage_get(k, i, &value);
            put("stage.");
            put_hex(k);
            one(".", i, hr, value);
        }
    }
    for (k = 0; k < 16; k++) {
        for (i = 0; i < 15; i++) {
            hr = sampler_get(k, i, &value);
            put("sampler.");
            put_hex(k);
            one(".", i, hr, value);
        }
    }
}

/* 設定の答えと、直後に読んだ値。 */
static void render_set(DWORD state, DWORD value) {
    DWORD got[2];
    DWORD hr = SLOT(CALL2, dev, DEVICE9_SET_RENDER_STATE)(dev, state, value);
    got[0] = render_get(state, &got[1]);
    put("set.render.");
    put_hex(state);
    d3d_words("", hr, got, 2);
}

static void stage_set(DWORD stage, DWORD state, DWORD value) {
    DWORD got[2];
    DWORD hr = SLOT(CALL3, dev, DEVICE9_SET_TEXTURE_STAGE_STATE)(dev, stage, state, value);
    got[0] = stage_get(stage, state, &got[1]);
    put("set.stage.");
    put_hex(stage);
    put(".");
    put_hex(state);
    d3d_words("", hr, got, 2);
}

static void sampler_set(DWORD sampler, DWORD state, DWORD value) {
    DWORD got[2];
    DWORD hr = SLOT(CALL3, dev, DEVICE9_SET_SAMPLER_STATE)(dev, sampler, state, value);
    got[0] = sampler_get(sampler, state, &got[1]);
    put("set.sampler.");
    put_hex(sampler);
    put(".");
    put_hex(state);
    d3d_words("", hr, got, 2);
}

static void setters(void) {
    /* 体験版 47d8 の設定。 */
    render_set(0x16, 1);
    render_set(0x07, 0);
    render_set(0x89, 0);
    render_set(0x1B, 1);
    render_set(0xAB, 1);
    render_set(0x14, 6);
    render_set(0x13, 5);
    stage_set(0, 1, 4);
    stage_set(0, 2, 2);
    stage_set(0, 3, 0);
    stage_set(0, 4, 2);
    stage_set(0, 5, 2);
    stage_set(0, 6, 0);
    sampler_set(0, 6, 2);
    sampler_set(0, 5, 2);
    /* 無い番号と範囲の外の値。 */
    render_set(0, 5);
    render_set(6, 5);
    render_set(0x16, 0);
    render_set(0x16, 99);
    render_set(0x16, 1);
    render_set(0x13, 0);
    render_set(0x13, 5);
    render_set(0x1B, 2);
    render_set(0x1B, 1);
    stage_set(0, 0, 5);
    stage_set(0, 12, 5);
    stage_set(0, 1, 0);
    stage_set(0, 1, 99);
    stage_set(0, 1, 4);
    sampler_set(0, 0, 5);
    sampler_set(0, 5, 9);
    sampler_set(0, 5, 2);
}

static void bindings(void) {
    void *texture = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, DEFAULT);
    void *system = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *buffer = NULL;
    void *other = (void *)0xCCCCCCCCu;
    DWORD words[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD value = 0xCCCCCCCCu;
    SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 112, 8, 0x144, DEFAULT, (DWORD)&buffer, 0);
    {
        CORNER *list = NULL;
        SLOT(CALL4, buffer, VERTEXBUFFER9_LOCK)(buffer, 0, 0, (DWORD)&list, 0);
        corner(&list[0], 2, 2, 0xFFFFFFFFu, 0, 0);
        corner(&list[1], 6, 2, 0xFFFFFFFFu, 1, 0);
        corner(&list[2], 2, 6, 0xFFFFFFFFu, 0, 1);
        corner(&list[3], 6, 6, 0xFFFFFFFFu, 1, 1);
        SLOT(CALL0, buffer, VERTEXBUFFER9_UNLOCK)(buffer);
    }
    line("device.refs", count_of(dev));
    line("texture.get.none", SLOT(CALL2, dev, DEVICE9_GET_TEXTURE)(dev, 0, (DWORD)&other));
    line("texture.get.none.null", other == NULL);
    line("texture.set", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture));
    line("texture.refs", count_of(texture));
    line("texture.get", SLOT(CALL2, dev, DEVICE9_GET_TEXTURE)(dev, 0, (DWORD)&other));
    line("texture.same", other == texture);
    line("texture.refs", count_of(texture));
    d3d_release("texture.release", texture);
    line("texture.set.system", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 1, (DWORD)system));
    line("texture.set.null", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 1, 0));
    line("fvf.get", SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&value));
    line("fvf.none", value);
    line("fvf.set", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x144));
    line("fvf.get", SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&value));
    line("fvf.value", value);
    line("fvf.zero", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0));
    line("fvf.get", SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&value));
    line("fvf.value", value);
    line("fvf.set", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x144));
    line("stream.none", SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, 0, (DWORD)&other, (DWORD)&words[0], (DWORD)&words[1]));
    line("stream.none.null", other == NULL);
    d3d_words("stream.none.words", 0, words, 2);
    line("stream.set", SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, (DWORD)buffer, 0, 28));
    line("buffer.refs", count_of(buffer));
    line("stream.get", SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, 0, (DWORD)&other, (DWORD)&words[0], (DWORD)&words[1]));
    line("stream.same", other == buffer);
    d3d_words("stream.words", 0, words, 2);
    d3d_release("buffer.release", buffer);
    /* 据えたままの最後の Release の後も装置が使えるか。 */
    d3d_release("texture.last", texture);
    d3d_release("buffer.last", buffer);
    line("device.refs", count_of(dev));
    line("scene.begin", SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev));
    line("scene.draw", SLOT(CALL3, dev, DEVICE9_DRAW_PRIMITIVE)(dev, 5, 0, 2));
    line("scene.end", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    line("texture.unset", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0));
    line("stream.unset", SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, 0, 0, 0));
    line("device.refs", count_of(dev));
    d3d_release("system.release", system);
}

static DWORD present(void) {
    return SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0);
}

static void scenes(void) {
    static const float place[4] = {8, 8, 24, 24};
    static const float whole[4] = {0, 0, 1, 1};
    HDC dc;
    SetLastError(1234);
    line("end.first", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    line("begin", SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev));
    line("begin.again", SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev));
    line("present.inside", present());
    line("end", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    line("scene.error", GetLastError());
    line("end.again", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    clear_target(0xFF204060u);
    line("draw.outside", draw_quad(place, whole, 0xFFFF8000u));
    line("draw.zero", SLOT(CALL3, dev, DEVICE9_DRAW_PRIMITIVE)(dev, 5, 0, 0));
    line("draw.error", GetLastError());
    line("present", present());
    line("present.error", GetLastError());
    SetLastError(1234);
    line("present.again", present());
    line("present.again.error", GetLastError());
    line("cooperative", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    dc = GetDC(window);
    line("window.pixel", GetPixel(dc, 2, 2));
    line("window.pixel", GetPixel(dc, 12, 12));
    ReleaseDC(window, dc);
}

/* 走査線の位置は時刻で変わるので、時刻に依らないことだけを書く: 答え、二語とも書くこと、64 回の問いの帰線の間の走査線と、語の範囲。 */
static void raster(void) {
    DWORD words[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD i, hr, blank_line = 0, wide = 0;
    SetLastError(1234);
    hr = SLOT(CALL2, dev, DEVICE9_GET_RASTER_STATUS)(dev, 0, (DWORD)words);
    line("raster", hr);
    line("raster.error", GetLastError());
    line("raster.filled", words[0] != 0xCCCCCCCCu && words[1] != 0xCCCCCCCCu);
    for (i = 0; i < 64; i++) {
        hr |= SLOT(CALL2, dev, DEVICE9_GET_RASTER_STATUS)(dev, 0, (DWORD)words);
        blank_line |= words[0] != 0 ? words[1] : 0;
        wide |= words[0] > 1 || words[1] >= 1000;
        Sleep(1);
    }
    line("raster.all", hr);
    line("raster.blank.line", blank_line);
    line("raster.wide", wide);
    words[0] = 0xCCCCCCCCu;
    line("raster.chain1", SLOT(CALL2, dev, DEVICE9_GET_RASTER_STATUS)(dev, 1, (DWORD)words));
    line("raster.chain1.kept", words[0]);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9state: start\r\n");
    open_device(64, 48);
    defaults();
    setters();
    bindings();
    ShowWindow(window, 1);
    scenes();
    raster();
    close_device();
    put("d3d9state: end\r\n");
    ExitProcess(42);
}
