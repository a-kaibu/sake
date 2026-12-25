/*
 * Direct3D 9 の固定機能の画素 (d3d9)。体験版 47d8 の描き方 (XYZRHW・DIFFUSE・TEX1 の三角形ストリップ 2 枚、
 * テクスチャの色と頂点の色の MODULATE、線形の標本、SRCALPHA・INVSRCALPHA の混ぜ) で、辺の覆い方、標本の位置と丸め、
 * 混ぜの丸めを測る。面の全体は FNV-1a のハッシュで、丸めの分かる列は値の並びで書く。
 */
#include "d3d9target.h"

#define CX 1024u
#define CY 576u

static DWORD digest(DWORD cx, DWORD cy) {
    DWORD pitch, x, y;
    DWORD hash = 0x811C9DC5u;
    const BYTE *bits = read_target(&pitch);
    for (y = 0; y < cy; y++) {
        for (x = 0; x < cx; x++) {
            hash = (hash ^ (word_at(bits, pitch, x, y) & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    close_target();
    return hash;
}

/* 面の y 行の x から count 個の画素。 */
static void row(const char *name, DWORD x, DWORD y, DWORD count) {
    DWORD pitch, i;
    DWORD got[32];
    const BYTE *bits = read_target(&pitch);
    for (i = 0; i < count; i++) {
        got[i] = word_at(bits, pitch, x + i, y) & 0xFFFFFFu;
    }
    close_target();
    d3d_words(name, 0, got, count);
}

/* 行 y の青の値の続きの長さ (値が変わるたびに、前の値と数)。 */
static void runs(const char *name, DWORD y, DWORD cx) {
    DWORD pitch, x;
    DWORD before, count = 0;
    const BYTE *bits = read_target(&pitch);
    put(name);
    put("=");
    before = word_at(bits, pitch, 0, y) & 0xFFu;
    for (x = 0; x < cx; x++) {
        DWORD now = word_at(bits, pitch, x, y) & 0xFFu;
        if (now != before) {
            put_hex(before << 16 | count);
            put(",");
            before = now;
            count = 0;
        }
        count++;
    }
    put_hex(before << 16 | count);
    put("\r\n");
    close_target();
}

/* 覆われた画素 (0 でないもの) を行ごとのビットで。 */
static void coverage(const char *name, DWORD cx, DWORD cy) {
    DWORD pitch, x, y;
    DWORD got[32];
    const BYTE *bits = read_target(&pitch);
    for (y = 0; y < cy; y++) {
        got[y] = 0;
        for (x = 0; x < cx; x++) {
            if ((word_at(bits, pitch, x, y) & 0xFFFFFFu) != 0) {
                got[y] |= 1u << x;
            }
        }
    }
    close_target();
    d3d_words(name, 0, got, cy);
}

static void begin(DWORD clear) {
    clear_target(clear);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
}

static void end(void) {
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
}

static void use(void *texture) {
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
}

/* SYSTEMMEM に書いて DEFAULT へ写したテクスチャ。`kind` 0 は乱数、1 は 0 と 255 の 2 画素の横、2 は番号。 */
static void *pattern(DWORD w, DWORD h, DWORD format, DWORD kind) {
    void *from = texture_of(w, h, 0, format, SYSTEMMEM);
    void *to = texture_of(w, h, 0, format, DEFAULT);
    DWORD pitch, x, y;
    BYTE *bits = lock_level(from, 0, &pitch);
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            DWORD value = noise(x, y);
            if (kind == 1) {
                value = x == 0 ? 0xFF000000u : 0xFFFFFFFFu;
            } else if (kind == 2) {
                value = 0xFF000000u | y << 8 | x;
            }
            *(DWORD *)(bits + y * pitch + 4 * x) = value;
        }
    }
    unlock_level(from);
    SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to);
    SLOT(CALL0, from, D3D9_RELEASE)(from);
    return to;
}

static void edges(void) {
    static const float half[4] = {-0.5f, -0.5f, 7.5f, 7.5f};
    static const float whole[4] = {0, 0, 8, 8};
    static const float near_half[4] = {0.49f, 0.51f, 7.49f, 7.51f};
    static const float fine[4] = {2.001953125f, 2.00390625f, 7.0029296875f, 7.001953125f};
    static const float past[4] = {-100.25f, -50.5f, 5, 6};
    static const float tex[4] = {0, 0, 1, 1};
    CORNER list[6];
    use(NULL);
    begin(0);
    draw_quad(half, tex, 0xFFFFFFFFu);
    end();
    coverage("cover.half", 12, 12);
    begin(0);
    draw_quad(whole, tex, 0xFFFFFFFFu);
    end();
    coverage("cover.whole", 12, 12);
    begin(0);
    draw_quad(near_half, tex, 0xFFFFFFFFu);
    end();
    coverage("cover.near", 12, 12);
    begin(0);
    draw_quad(fine, tex, 0xFFFFFFFFu);
    end();
    coverage("cover.fine", 12, 12);
    begin(0);
    draw_quad(past, tex, 0xFFFFFFFFu);
    end();
    coverage("cover.past", 12, 12);
    /* 斜めの辺を分け合う二枚を足して、重なりと隙間を見る。 */
    render_state(0x1B, 1);
    render_state(0x13, 2);
    render_state(0x14, 2);
    begin(0);
    corner(&list[0], 1, 1, 0xFF000040u, 0, 0);
    corner(&list[1], 19.3f, 4.7f, 0xFF000040u, 0, 0);
    corner(&list[2], 3.2f, 17.9f, 0xFF000040u, 0, 0);
    corner(&list[3], 3.2f, 17.9f, 0xFF000040u, 0, 0);
    corner(&list[4], 19.3f, 4.7f, 0xFF000040u, 0, 0);
    corner(&list[5], 22, 22, 0xFF000040u, 0, 0);
    draw(4, 2, list, 6);
    end();
    coverage("cover.shared", 24, 24);
    line("cover.shared.digest", digest(24, 24));
    render_state(0x1B, 0);
    /* 裏向き (既定の CULLMODE は CCW)。 */
    begin(0);
    corner(&list[0], 1, 1, 0xFFFFFFFFu, 0, 0);
    corner(&list[1], 1, 9, 0xFFFFFFFFu, 0, 0);
    corner(&list[2], 9, 1, 0xFFFFFFFFu, 0, 0);
    draw(4, 1, list, 3);
    end();
    coverage("cover.ccw", 12, 12);
    render_state(0x16, 1);
    begin(0);
    draw(4, 1, list, 3);
    end();
    coverage("cover.none", 12, 12);
    /* 頂点の色の補間。 */
    begin(0);
    corner(&list[0], -0.5f, -0.5f, 0xFF000000u, 0, 0);
    corner(&list[1], 1023.5f, -0.5f, 0xFF0000FFu, 0, 0);
    corner(&list[2], -0.5f, 575.5f, 0xFF00FF00u, 0, 0);
    corner(&list[3], 1023.5f, 575.5f, 0xFFFF0000u, 0, 0);
    draw(5, 2, list, 4);
    end();
    runs("gouraud.row0", 0, CX);
    row("gouraud.row300", 500, 300, 16);
    line("gouraud.digest", digest(CX, CY));
}

static void samples(void) {
    static const float full[4] = {-0.5f, -0.5f, CX - 0.5f, CY - 0.5f};
    static const float trial_place[4] = {0, 0, CX, CY};
    static const float trial_tex[4] = {0.000244140625f, 0.00048828125f, 0.6253662109375f, 0.70385742187500f};
    static const float tex[4] = {0, 0, 1, 1};
    static const float zoom[4] = {0.1f, 0.2f, 0.37f, 0.61f};
    void *two = pattern(2, 1, D3DFMT_X8R8G8B8, 1);
    void *big = pattern(2048, 1024, D3DFMT_X8R8G8B8, 0);
    void *index = pattern(256, 256, D3DFMT_X8R8G8B8, 2);
    render_state(0x16, 1);
    use(two);
    begin(0);
    draw_quad(full, tex, 0xFFFFFFFFu);
    end();
    runs("point.wrap", 0, CX);
    sampler_state(5, 2);
    sampler_state(6, 2);
    begin(0);
    draw_quad(full, tex, 0xFFFFFFFFu);
    end();
    runs("linear.wrap", 0, CX);
    sampler_state(1, 3);
    sampler_state(2, 3);
    begin(0);
    draw_quad(full, tex, 0xFFFFFFFFu);
    end();
    runs("linear.clamp", 0, CX);
    sampler_state(1, 1);
    sampler_state(2, 1);
    /* 点の標本の番号。 */
    sampler_state(5, 1);
    sampler_state(6, 1);
    use(index);
    begin(0);
    draw_quad(trial_place, zoom, 0xFFFFFFFFu);
    end();
    runs("point.zoom", 0, CX);
    line("point.zoom.digest", digest(CX, CY));
    sampler_state(5, 2);
    sampler_state(6, 2);
    begin(0);
    draw_quad(trial_place, zoom, 0xFFFFFFFFu);
    end();
    row("linear.zoom.row100", 500, 100, 32);
    line("linear.zoom.digest", digest(CX, CY));
    /* 体験版 47d8 の一枚の絵。 */
    use(big);
    stage_state(0, 1, 4);
    stage_state(0, 2, 2);
    stage_state(0, 3, 0);
    stage_state(0, 4, 2);
    stage_state(0, 5, 2);
    stage_state(0, 6, 0);
    render_state(0x07, 0);
    render_state(0x89, 0);
    render_state(0x1B, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    begin(0xFF000000u);
    draw_quad(trial_place, trial_tex, 0x00FFFFFFu);
    end();
    row("trial.row0", 0, 0, 32);
    row("trial.row0.end", CX - 32, 0, 32);
    row("trial.row1", 0, 1, 32);
    row("trial.row300", 500, 300, 32);
    row("trial.row575", CX - 32, CY - 1, 32);
    line("trial.digest", digest(CX, CY));
    render_state(0x1B, 0);
    use(NULL);
    SLOT(CALL0, two, D3D9_RELEASE)(two);
    SLOT(CALL0, big, D3D9_RELEASE)(big);
    SLOT(CALL0, index, D3D9_RELEASE)(index);
}

/* 256 × 256 の全ての組を一枚で: 列はテクスチャの青、行は頂点の色か描く先の色。 */
static void arithmetic(void) {
    void *index = pattern(256, 256, D3DFMT_A8R8G8B8, 2);
    void *alpha = NULL;
    void *from = texture_of(256, 256, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    static const float place[4] = {-0.5f, -0.5f, 255.5f, 255.5f};
    static const float tex[4] = {0, 0, 1, 1};
    DWORD pitch, x, y;
    BYTE *bits;
    alpha = texture_of(256, 256, 0, D3DFMT_A8R8G8B8, DEFAULT);
    bits = lock_level(from, 0, &pitch);
    for (y = 0; y < 256; y++) {
        for (x = 0; x < 256; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = y << 24 | x << 16 | 0x80u << 8 | (255 - x);
        }
    }
    unlock_level(from);
    SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)alpha);
    render_state(0x16, 1);
    sampler_state(5, 1);
    sampler_state(6, 1);
    /* MODULATE: 256 本の横の帯の頂点の色。 */
    stage_state(0, 1, 4);
    stage_state(0, 2, 2);
    stage_state(0, 3, 0);
    use(index);
    begin(0);
    for (y = 0; y < 256; y++) {
        const float band[4] = {-0.5f, (float)y - 0.5f, 255.5f, (float)y + 0.5f};
        const float level[4] = {0, (float)y / 256, 1, (float)(y + 1) / 256};
        draw_quad(band, level, 0xFF000000u | y);
    }
    end();
    line("modulate.digest", digest(256, 256));
    row("modulate.row127", 100, 127, 32);
    row("modulate.row255", 224, 255, 32);
    /* SRCALPHA・INVSRCALPHA: 行はアルファ、列はテクスチャの色、描く先は三通り。 */
    stage_state(0, 1, 2);
    stage_state(0, 4, 2);
    render_state(0x1B, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    use(alpha);
    begin(0xFF000000u);
    draw_quad(place, tex, 0xFFFFFFFFu);
    end();
    line("blend.black", digest(256, 256));
    row("blend.black.row128", 100, 128, 32);
    begin(0xFFFFFFFFu);
    draw_quad(place, tex, 0xFFFFFFFFu);
    end();
    line("blend.white", digest(256, 256));
    row("blend.white.row127", 100, 127, 32);
    begin(0xFF123456u);
    draw_quad(place, tex, 0xFFFFFFFFu);
    end();
    line("blend.gray", digest(256, 256));
    row("blend.gray.row77", 100, 77, 32);
    render_state(0x14, 2);
    begin(0xFF123456u);
    draw_quad(place, tex, 0xFFFFFFFFu);
    end();
    line("blend.one", digest(256, 256));
    row("blend.one.row77", 100, 77, 32);
    render_state(0x1B, 0);
    use(NULL);
    SLOT(CALL0, index, D3D9_RELEASE)(index);
    SLOT(CALL0, alpha, D3D9_RELEASE)(alpha);
    SLOT(CALL0, from, D3D9_RELEASE)(from);
}

/* 描く先 (X8R8G8B8) の使わない 1 バイトと、テクスチャの無いときのアルファ。一画素の語をそのまま書く。 */
static void unused(const char *name, void *texture, DWORD color, DWORD source, DWORD into) {
    static const float place[4] = {2, 2, 6, 6};
    static const float tex[4] = {0, 0, 1, 1};
    DWORD pitch;
    DWORD got[2];
    const BYTE *bits;
    use(texture);
    render_state(0x1B, source != 0);
    render_state(0x13, source == 0 ? 2 : source);
    render_state(0x14, source == 0 ? 1 : into);
    begin(0x12345678u);
    draw_quad(place, tex, color);
    end();
    bits = read_target(&pitch);
    got[0] = word_at(bits, pitch, 0, 0);
    got[1] = word_at(bits, pitch, 3, 3);
    close_target();
    d3d_words(name, 0, got, 2);
}

static void *plain(DWORD format, DWORD color) {
    void *from = texture_of(8, 8, 0, format, SYSTEMMEM);
    void *to = texture_of(8, 8, 0, format, DEFAULT);
    DWORD pitch, i;
    BYTE *bits = lock_level(from, 0, &pitch);
    for (i = 0; i < 64; i++) {
        *(DWORD *)(bits + i / 8 * pitch + 4 * (i % 8)) = color;
    }
    unlock_level(from);
    SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to);
    SLOT(CALL0, from, D3D9_RELEASE)(from);
    return to;
}

static void words(void) {
    void *alpha = plain(D3DFMT_A8R8G8B8, 0x40A0B0C0u);
    void *opaque = plain(D3DFMT_X8R8G8B8, 0x40A0B0C0u);
    stage_state(0, 1, 4);
    stage_state(0, 2, 2);
    stage_state(0, 3, 0);
    stage_state(0, 4, 2);
    stage_state(0, 5, 2);
    unused("word.none.replace", NULL, 0x80FF8040u, 0, 0);
    unused("word.none.sum", NULL, 0x80402010u, 2, 2);
    unused("word.none.over", NULL, 0x80FF8040u, 5, 6);
    unused("word.none.glow", NULL, 0x80FF8040u, 5, 2);
    unused("word.alpha.replace", alpha, 0x80FF8040u, 0, 0);
    unused("word.alpha.sum", alpha, 0x80402010u, 2, 2);
    unused("word.alpha.over", alpha, 0x80FF8040u, 5, 6);
    unused("word.alpha.glow", alpha, 0x80FF8040u, 5, 2);
    unused("word.opaque.replace", opaque, 0x80FF8040u, 0, 0);
    unused("word.opaque.over", opaque, 0x80FF8040u, 5, 6);
    render_state(0x1B, 0);
    use(NULL);
    SLOT(CALL0, alpha, D3D9_RELEASE)(alpha);
    SLOT(CALL0, opaque, D3D9_RELEASE)(opaque);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9draw: start\r\n");
    open_device(CX, CY);
    edges();
    samples();
    arithmetic();
    words();
    close_device();
    put("d3d9draw: end\r\n");
    ExitProcess(42);
}
