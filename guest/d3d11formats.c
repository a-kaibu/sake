/*
 * 形の表の外の番号の縦断シナリオ (体験版 35b2 の Unity が 0xFFFFFFFF を渡す): CheckFormatSupport と CheckMultisampleQualityLevels の、
 * DXGI_FORMAT の名のある番号より後と、2 の冪でない標本の数、NULL の出力先 (CheckMultisampleQualityLevels だけ。CheckFormatSupport の NULL は落ちる)。続く番号の答えが同じ間は一行にまとめる。
 */
#include "d3d11.h"

typedef DWORD(WINAPI *TWO)(void *object, DWORD index, DWORD *out);
typedef DWORD(WINAPI *THREE)(void *object, DWORD format, DWORD samples, DWORD *out);

static const DWORD SAMPLES[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 15, 16, 17, 32, 33, 64, 0x80000000, 0xFFFFFFFF};
enum { SAMPLE_COUNT = sizeof(SAMPLES) / sizeof(SAMPLES[0]), WORDS = 3 + 2 * SAMPLE_COUNT };

static void question(void *device, DWORD format, DWORD *words) {
    DWORD i;
    words[1] = 0xCCCCCCCC;
    SetLastError(1234u);
    words[0] = SLOT(TWO, device, DEVICE3_CHECK_FORMAT_SUPPORT)(device, format, &words[1]);
    for (i = 0; i < SAMPLE_COUNT; i++) {
        words[4 + 2 * i] = 0xCCCCCCCC;
        words[3 + 2 * i] = SLOT(THREE, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS)(device, format, SAMPLES[i], &words[4 + 2 * i]);
    }
    words[2] = GetLastError();
}

static BOOL same(const DWORD *left, const DWORD *right) {
    DWORD i;
    for (i = 0; i < WORDS; i++) {
        if (left[i] != right[i]) {
            return 0;
        }
    }
    return 1;
}

static void show(DWORD first, DWORD last, const DWORD *words) {
    DWORD i;
    put("formats");
    put_value("first", first);
    put_value("last", last);
    put_value("hr", words[0]);
    put_value("support", words[1]);
    put_value("error", words[2]);
    put("\r\n");
    for (i = 0; i < SAMPLE_COUNT; i++) {
        put(" ");
        put_value("samples", SAMPLES[i]);
        put_value("hr", words[3 + 2 * i]);
        put_value("levels", words[4 + 2 * i]);
        put("\r\n");
    }
}

static void range(void *device, DWORD first, DWORD count) {
    static DWORD kept[WORDS], words[WORDS];
    DWORD start = first, i, k;
    question(device, first, kept);
    for (i = 1; i < count; i++) {
        question(device, first + i, words);
        if (!same(kept, words)) {
            show(start, first + i - 1, kept);
            start = first + i;
            for (k = 0; k < WORDS; k++) {
                kept[k] = words[k];
            }
        }
    }
    show(start, first + count - 1, kept);
}

void entry(void) {
    static const DWORD LEVEL = 0xB000;
    void *factory = NULL, *adapter = NULL, *device = NULL, *context = NULL;
    DWORD level = 0, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11formats: start\r\n");
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    for (i = 0; SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS)(factory, i, &adapter) == 0; i++) {
        static DWORD desc[80];
        SLOT(GET, adapter, ADAPTER2_GET_DESC)(adapter, desc);
        if (desc[64] == 0x1414) {
            break;
        }
        SLOT(COUNT, adapter, RELEASE)(adapter);
        adapter = NULL;
    }
    line("create", D3D11CreateDevice(adapter, 0, NULL, 0, &LEVEL, 1, 7, &device, &level, &context));
    range(device, 0, 2);
    range(device, 0x1C, 1);
    range(device, 0x42, 1);
    range(device, 0x44, 1);
    range(device, 0x57, 1);
    range(device, 0x74, 0x100 - 0x74);
    range(device, 0xFFFF, 2);
    range(device, 0x7FFFFFFF, 2);
    range(device, 0xFFFFFFF0, 16);
    line("levels.null", SLOT(THREE, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS)(device, 0x1C, 1, NULL));
    line("levels.null.unknown", SLOT(THREE, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS)(device, 0xFFFFFFFF, 1, NULL));
    put("d3d11formats: end\r\n");
    ExitProcess(42);
}
