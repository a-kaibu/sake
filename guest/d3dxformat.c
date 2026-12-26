/*
 * D3DXCheckTextureRequirements (d3dx9_35.dll) が装置の受ける形式から何を選び、何の順に聞くか。
 *
 * 自作の装置 (d3dxtexfake.h) が受ける形式を変えながら聞く。
 */
#include "d3dxtexfake.h"

static void small(DWORD value) {
    char text[3];
    const char *digits = "0123456789";
    text[0] = digits[value / 10 % 10];
    text[1] = digits[value % 10];
    text[2] = 0;
    put(text);
}

/* 頼んだ形式を装置が受けないときに、何を順に選ぶか (選んだものも受けないことにして繰り返す)。番号は FORMATS の位置。 */
static void ranking(DWORD usage) {
    DWORD f, i;
    restricted = 1;
    for (f = 0; f < FORMAT_COUNT; f++) {
        put("rank ");
        small(f);
        put(":");
        for (i = 0; i < FORMAT_COUNT; i++) {
            refused[i] = 0;
        }
        refused[f] = 1;
        for (;;) {
            DWORD w = 16, h = 16, m = 1, format = FORMATS[f], chosen;
            HRESULT hr = D3DXCheckTextureRequirements(device, &w, &h, &m, usage, &format, 0);
            if (hr != 0) {
                put(" !");
                put_hex((DWORD)hr);
                break;
            }
            chosen = index_of(format);
            put(" ");
            small(chosen);
            if (chosen >= FORMAT_COUNT || refused[chosen]) {
                break;
            }
            refused[chosen] = 1;
        }
        put("\r\n");
    }
    restricted = 0;
}

/* 表に無い形式を頼み、装置が限られた形式だけを受けるときの選び方。 */
static void unknown_ranking(DWORD requested) {
    DWORD i;
    restricted = 1;
    logging = 0;
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = 0;
    }
    put("unknown ");
    put_hex(requested);
    put(":");
    for (;;) {
        DWORD w = 16, h = 16, m = 1, format = requested, chosen;
        HRESULT hr = D3DXCheckTextureRequirements(device, &w, &h, &m, 0, &format, 0);
        if (hr != 0) {
            put(" !");
            put_hex((DWORD)hr);
            break;
        }
        chosen = index_of(format);
        put(" ");
        small(chosen);
        if (chosen >= FORMAT_COUNT || refused[chosen]) {
            break;
        }
        refused[chosen] = 1;
    }
    put("\r\n");
    restricted = 0;
}

void entry(void) {
    setup("d3dxformat");
    logging = 0;
    ranking(0);
    unknown_ranking(0);
    unknown_ranking(999);
    unknown_ranking(0xFFFFFFFDu);
    put("d3dxformat: end\r\n");
    ExitProcess(42);
}
