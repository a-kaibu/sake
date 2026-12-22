/* 名前を一つ尋ねて、答え・最後のエラー・種類と、返した読み手の居場所を書く (wicnames.c・wicnumbers.c)。 */
#include "wicmeta.h"

/* 塊なら、その読み手を返す。 */
static void *asked(void *reader, const char *text, DWORD depth) {
    DWORD variant[4] = {0, 0, 0, 0}, error, kind;
    WCHAR name[128];
    void *inner = NULL;
    HRESULT hr;
    widen(name, text);
    SetLastError(MARK);
    hr = CALL2(reader, READER_GET, name, variant);
    error = GetLastError();
    pad(depth);
    put_wide(name);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    if (hr == 0) {
        kind = variant[0] & 0xffff;
        put(" vt=");
        put_hex(kind);
        if (kind == 13) {
            WCHAR place[64];
            DWORD count = FILLED;
            QUERY((void *)variant[2], &IID_READER, &inner);
            RELEASE((void *)variant[2]);
            hr = CALL3(inner, READER_LOCATION, 64, place, &count);
            put(" location=");
            put_hex((DWORD)hr);
            put(" ");
            put_hex(count);
            put(" ");
            if (hr == 0) {
                put_wide(place);
            }
        } else if (kind == 0x11 || kind == 0x12 || kind == 0x13) {
            put(" ");
            put_hex(variant[2]);
        } else if (kind == 30) {
            put(" ");
            put((const char *)variant[2]);
        }
    }
    put("\r\n");
    return inner;
}
