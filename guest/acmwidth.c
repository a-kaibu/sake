/*
 * msacm32 の、ハンドルと構造体の形が番地の幅で変わらない関数を 32 ビットと x64 の両方で呼ぶ。
 *
 * 駆動部と流れは開かず、駆動部を指定しない問い合わせと、無いハンドルの答えと最後のエラーを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "acm.h"

typedef HANDLE HACMDRIVERID;

IMPORT DWORD WINAPI acmGetVersion(void);
IMPORT UINT WINAPI acmDriverID(HANDLE object, HACMDRIVERID *id, DWORD flags);
IMPORT UINT WINAPI acmDriverClose(HACMDRIVER driver, DWORD flags);
IMPORT UINT WINAPI acmDriverRemove(HACMDRIVERID id, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsA(HACMDRIVER driver, void *details, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsW(HACMDRIVER driver, void *details, DWORD flags);

typedef struct {
    DWORD size;
    DWORD index;
    DWORD tag;
    DWORD format_size;
    DWORD support;
    DWORD standards;
    unsigned char name[96];
} TAG_DETAILS;

static void end(void) {
    put("\r\n");
}

static void value_of(const char *name, HANDLE object, UINT metric) {
    DWORD value = 0xCCCCCCCCu;
    SetLastError(MARK);
    answer(name, acmMetrics(object, metric, &value));
    put_value(" value", value);
    end();
}

static void tag(const char *name, DWORD index, DWORD flags, DWORD size, BOOL wide) {
    static TAG_DETAILS details;
    zero(&details, sizeof details);
    details.size = size;
    details.index = index;
    SetLastError(MARK);
    answer(name, wide ? acmFormatTagDetailsW(0, &details, flags) : acmFormatTagDetailsA(0, &details, flags));
    put_value(" tag", details.tag);
    put_value(" format", details.format_size);
    put_value(" standards", details.standards);
    put_value(" name", details.name[0]);
    end();
}

static void handles(void) {
    HACMDRIVERID id = 0;
    DWORD bytes = 0xCCCCCCCCu;
    SetLastError(MARK);
    answer("id.null", acmDriverID(0, &id, 0));
    put_value(" id", id != 0);
    end();
    SetLastError(MARK);
    answer("close.null", acmDriverClose(0, 0));
    end();
    SetLastError(MARK);
    answer("remove.null", acmDriverRemove(0, 0));
    end();
    SetLastError(MARK);
    answer("stream.close", acmStreamClose(0, 0));
    end();
    SetLastError(MARK);
    answer("stream.reset", acmStreamReset(0, 0));
    end();
    SetLastError(MARK);
    answer("stream.size", acmStreamSize(0, 16, &bytes, 0));
    put_value(" bytes", bytes);
    end();
}

static void suggest(void) {
    static FORMAT from, to;
    DWORD i;
    pcm_format(&from, 1, 8000, 16);
    zero(&to, sizeof to);
    SetLastError(MARK);
    answer("suggest", acmFormatSuggest(0, &from, &to, 18, 0));
    put_words(" format", (const BYTE *)&to, 9);
    end();
    for (i = 0; i < 4; i++) {
        zero(&to, sizeof to);
        to.words[0] = i == 3 ? 0x55 : TAG_PCM;
        SetLastError(MARK);
        answer("suggest.tag", acmFormatSuggest(0, &from, &to, 18, i == 0 ? 0 : 0x00010000u));
        put_value(" first", to.words[0]);
        end();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmwidth: start\r\n");
    SetLastError(MARK);
    answer("version", acmGetVersion());
    end();
    handles();
    value_of("count.drivers", 0, 1);
    value_of("count.codecs", 0, 2);
    value_of("max.format", 0, 50);
    value_of("unknown.metric", 0, 0x999);
    tag("tag.a", 0, 0, 72, FALSE);
    tag("tag.w", 0, 0, 120, TRUE);
    tag("tag.short", 0, 0, 20, FALSE);
    tag("tag.past", 0x100, 0, 72, FALSE);
    SetLastError(MARK);
    answer("remove.again", acmDriverRemove(0, 0));
    end();
    suggest();
    put("acmwidth: exit\r\n");
    ExitProcess(42);
}
