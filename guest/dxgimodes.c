/*
 * IDXGIOutput の画面の設定の一覧の縦断シナリオ (体験版 35b2 の Unity が最初の出力の一覧を R8G8B8A8 で二度尋ねる順)。
 *
 * - list.*: 形式と旗ごとの GetDisplayModeList の数。0x1C の旗 0 は全ての設定を書き、他の形式は 0x1C と同じ並びかを書く。
 * - room.*: 数の足りない・余る・NULL の入れ物。
 * - closest.*: FindClosestMatchingMode の、一覧にある大きさ・無い大きさ・刷新の速さを決めた求め。
 * - gdi.*: EnumDisplaySettingsA の 32 ビットの設定と、同じ大きさの設定が一覧にあるか。
 *
 * 画面の設定は機械で変わるので、CI の Windows (windows-2025) だけで測る。
 */
#include "dxgi.h"

IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);
IMPORT DWORD WINAPI EnumDisplaySettingsA(LPCSTR device, DWORD index, void *mode);

typedef struct {
    DWORD width, height, numerator, denominator, format, order, scaling;
} MODE;

typedef DWORD(WINAPI *LIST)(void *output, DWORD format, DWORD flags, DWORD *count, MODE *modes);
typedef DWORD(WINAPI *CLOSEST)(void *output, const MODE *wanted, MODE *found, void *device);

#define MOST 512
static MODE first[MOST], modes[MOST];
static DWORD firsts;

static void put_mode(const MODE *mode) {
    put_value("width", mode->width);
    put_value("height", mode->height);
    put_value("rate", mode->numerator);
    put_value("per", mode->denominator);
    put_value("format", mode->format);
    put_value("order", mode->order);
    put_value("scaling", mode->scaling);
}

static void end(void) {
    put("\r\n");
}

static DWORD list(void *output, DWORD format, DWORD flags, DWORD *many, MODE *into) {
    SetLastError(1234u);
    return SLOT(LIST, output, OUTPUT_GET_DISPLAY_MODE_LIST)(output, format, flags, many, into);
}

static void ask_list(void *output, DWORD format, DWORD flags) {
    DWORD many = 0x55, answer, i, same = 1;
    put_value("list format", format);
    put_value("flags", flags);
    answer = list(output, format, flags, &many, NULL);
    put_value("hr", answer);
    put_value("error", GetLastError());
    put_value("count", many);
    if (answer == 0 && many != 0 && many <= MOST) {
        answer = list(output, format, flags, &many, modes);
        put_value("again", answer);
        put_value("error", GetLastError());
        put_value("count", many);
        same = many == firsts;
        for (i = 0; same && i < many; i++) {
            same = modes[i].width == first[i].width && modes[i].height == first[i].height && modes[i].numerator == first[i].numerator &&
                   modes[i].denominator == first[i].denominator && modes[i].order == first[i].order && modes[i].scaling == first[i].scaling &&
                   modes[i].format == format;
        }
        put_value("like_first", same);
    }
    end();
}

static void ask_closest(void *output, const char *name, DWORD width, DWORD height, DWORD rate, DWORD per, DWORD format) {
    MODE wanted, found = {0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55};
    wanted.width = width;
    wanted.height = height;
    wanted.numerator = rate;
    wanted.denominator = per;
    wanted.format = format;
    wanted.order = 0;
    wanted.scaling = 0;
    SetLastError(1234u);
    put(name);
    put_value("hr", SLOT(CLOSEST, output, OUTPUT_FIND_CLOSEST_MATCHING_MODE)(output, &wanted, &found, NULL));
    put_value("error", GetLastError());
    put_mode(&found);
    end();
}

void entry(void) {
    static const DWORD FORMATS[] = {0x1D, 0x57, 0x5B, 0x18, 0x0A, 0x55, 0x56, 0x58, 0x29, 0x00, 0x1B, 0x7FFFFFFF};
    static DWORD gdi[39];
    void *factory = NULL, *adapter = NULL, *output = NULL;
    DWORD i, k, many, answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dxgimodes: start\r\n");
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS)(factory, 0, &adapter);
    line("output", SLOT(ENUM, adapter, ADAPTER2_ENUM_OUTPUTS)(adapter, 0, &output));
    if (output == NULL) {
        ExitProcess(1);
    }
    answer = list(output, 0x1C, 0, &firsts, NULL);
    line("first", answer);
    line("count", firsts);
    if (firsts > MOST) {
        ExitProcess(2);
    }
    answer = list(output, 0x1C, 0, &firsts, first);
    line("filled", answer);
    line("error", GetLastError());
    for (i = 0; i < firsts; i++) {
        put("mode");
        put_mode(&first[i]);
        end();
    }
    for (i = 0; i < 4; i++) {
        ask_list(output, 0x1C, i);
    }
    ask_list(output, 0x1C, 4);
    ask_list(output, 0x1C, 8);
    for (i = 0; i < sizeof(FORMATS) / sizeof(FORMATS[0]); i++) {
        ask_list(output, FORMATS[i], 0);
    }
    many = list(output, 0x1C, 2, &k, NULL) == 0 && k <= MOST ? k : 0;
    if (many != 0 && list(output, 0x1C, 2, &many, modes) == 0) {
        for (i = 0; i < many && i < 8; i++) {
            put("scaled");
            put_mode(&modes[i]);
            end();
        }
    }
    modes[1].width = 0x55;
    many = 1;
    put("room.one");
    put_value("hr", list(output, 0x1C, 0, &many, modes));
    put_value("error", GetLastError());
    put_value("count", many);
    put_value("beyond", modes[1].width);
    put_mode(&modes[0]);
    end();
    many = MOST;
    put("room.more");
    put_value("hr", list(output, 0x1C, 0, &many, modes));
    put_value("count", many);
    end();
    many = 0;
    put("room.zero");
    put_value("hr", list(output, 0x1C, 0, &many, modes));
    put_value("count", many);
    end();
    put("room.null");
    put_value("hr", list(output, 0x1C, 0, NULL, NULL));
    put_value("error", GetLastError());
    end();
    ask_closest(output, "closest.same", 1024, 768, 0, 0, 0x1C);
    ask_closest(output, "closest.other", 1024, 720, 0, 0, 0x1C);
    ask_closest(output, "closest.rate", 1024, 768, 60, 1, 0x1C);
    ask_closest(output, "closest.fast", 1280, 720, 75, 1, 0x1C);
    ask_closest(output, "closest.zero", 0, 0, 0, 0, 0x1C);
    ask_closest(output, "closest.half", 1024, 0, 0, 0, 0x1C);
    ask_closest(output, "closest.unknown", 1024, 768, 0, 0, 0);
    ask_closest(output, "closest.large", 8000, 6000, 0, 0, 0x1C);
    for (i = 0; i < 200; i++) {
        ((unsigned short *)gdi)[18] = 156;
        if (EnumDisplaySettingsA(NULL, i, gdi) == 0) {
            break;
        }
        if (gdi[26] == 32) {
            for (k = 0, many = 0; k < firsts; k++) {
                many += first[k].width == gdi[27] && first[k].height == gdi[28];
            }
            put("gdi");
            put_value("width", gdi[27]);
            put_value("height", gdi[28]);
            put_value("rate", gdi[30]);
            put_value("listed", many);
            end();
        }
    }
    put("dxgimodes: end\r\n");
    ExitProcess(42);
}
