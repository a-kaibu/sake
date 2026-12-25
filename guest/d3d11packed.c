/*
 * Direct3D 11 の、塊に縮めたテクスチャ (BC1・BC2・BC3) の標本の答え (体験版 35b2 の Unity が題名の画面で読む形)。
 *
 * - 点で取ったテクセル: 端の色の広げ方、間の色、BC1 の三色の塊、アルファ。
 * - 隣と段を混ぜた標本と、4 より小さい段。
 *
 * シェーダーは guest/d3d11draw_shaders.h。描いた先を staging へ写し、語かその畳んだ値 (FNV-1a) を書く。
 */
#include "d3d11paint.h"
#include "d3d11pick.h"

enum { BC1 = 0x47, BC2 = 0x4A, BC3 = 0x4D };

void entry(void) {
    static const DWORD FORMATS[] = {BC1, BC2, BC3};
    static const DWORD MODES[][3] = {{0, 1, 1}, {0x14, 3, 3}, {0x14, 1, 1}, {0x15, 1, 2}, {0x10, 4, 3}, {1, 1, 1}};
    static unsigned char blocks[16 * 16];
    DWORD i, k;
    void *sample, *level;
    TARGET bytes, reals;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11packed: start\r\n");
    open_paint();
    sample = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    level = shader(PS_LEVEL, sizeof PS_LEVEL);
    for (i = 0; i < sizeof blocks; i++) {
        blocks[i] = (unsigned char)next();
    }
    for (i = 0; i < MANY(FORMATS); i++) {
        /* 16×16 から 1×1 までの段。塊は 16・4・1・1・1 個。 */
        TEXTURE2 desc = {16, 16, 5, 1, FORMATS[i], 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        DWORD size = FORMATS[i] == BC1 ? 8 : 16;
        INITIAL data[5];
        void *made, *view = NULL, *used;
        for (k = 0; k < 5; k++) {
            data[k].memory = blocks + (k == 0 ? 0 : 16 * (k + 1));
            data[k].pitch = (k == 0 ? 4 : k == 1 ? 2 : 1) * size;
            data[k].slice = 0;
        }
        made = texture(&desc, data);
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view));
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
        for (k = 0; k < 5; k++) {
            /* 段ごとの、点で取った全てのテクセル。 */
            DWORD across = 16 >> k;
            bytes = target(across, across, BYTES);
            used = sampler(0, 3, 3, 0, 1, (float)k, (float)k);
            use(sample);
            clear(&bytes, 0, 0, 0, 0);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            put_value("format", FORMATS[i]);
            put_value("level", k);
            done();
            show(" texels", &bytes, 1);
            release(used);
            drop(&bytes);
        }
        reals = target(16, 16, FLOATS);
        for (k = 0; k < MANY(MODES); k++) {
            used = sampler(MODES[k][0], MODES[k][1], MODES[k][2], 0, 1, 0, 1000);
            put_value("format", FORMATS[i]);
            put_value("filter", MODES[k][0]);
            put_value("u", MODES[k][1]);
            put_value("v", MODES[k][2]);
            done();
            use(sample);
            clear(&reals, 9, 9, 9, 9);
            whole(0.5f, -0.3f, -0.2f, 0.6f, 1.3f, 0, 0);
            show(" near", &reals, i != 1 && k == 1);
            clear(&reals, 9, 9, 9, 9);
            whole(0.5f, 0.1f, 0.2f, 1.7f, 5.3f, 0, 0);
            show(" far", &reals, 0);
            use(level);
            clear(&reals, 9, 9, 9, 9);
            corner(0, -1, 1, 0.5f, 1, 0, 0, -1, 0);
            corner(1, 3, 1, 0.5f, 1, 2, 0, 11, 0);
            corner(2, -1, -3, 0.5f, 1, 0, 2, -1, 0);
            draw(3);
            show(" level", &reals, 0);
            release(used);
        }
        drop(&reals);
        release(view);
        release(made);
    }
    put("d3d11packed: end\r\n");
    ExitProcess(42);
}
