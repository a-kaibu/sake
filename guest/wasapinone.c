#include "wasapi.h"
/*
 * 音の入力の終端が無い機械の縦断シナリオ (体験版 35b2 の FMOD は入力の終端も尋ねる): 空の集まりと、既定の終端の無い答え。
 */

static const char *const ROLES[] = {"console", "multimedia", "communications"};

void entry(void) {
    void *enumerator = NULL, *collection = NULL, *device = KEPT;
    DWORD i, count = 0x55555555u;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapinone: start\r\n");
    line("initialize", CoInitialize(NULL));
    line("create", CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator));
    SetLastError(1234u);
    answer("list", SLOT(PICK, enumerator, ENUMERATOR_ENUM_AUDIO_ENDPOINTS)(enumerator, 1, 1, &collection));
    answer("count", SLOT(WORD_OUT, collection, COLLECTION_GET_COUNT)(collection, &count));
    line("  count", count);
    answer("item", SLOT(BY_NUMBER, collection, COLLECTION_ITEM)(collection, 0, &device));
    pointer("made", device);
    line("release", release(collection));
    for (i = 0; i < 3; i++) {
        device = KEPT;
        SetLastError(1234u);
        answer(ROLES[i], SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 1, i, &device));
        pointer("made", device);
    }
    put("wasapinone: end\r\n");
    ExitProcess(42);
}
