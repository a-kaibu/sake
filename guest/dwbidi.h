/* AnalyzeBidi を呼ぶゲストの受け手と、一回の分析。 */
#include "dwsource.h"

typedef HRESULT(WINAPI *ANALYZERFN)(void *self, void **got);
typedef HRESULT(WINAPI *ANALYZEFN)(void *self, void *source, DWORD position, DWORD length, void *sink);

static void *analyzer;
static HRESULT sink_failing;
static BOOL sink_shown;
static unsigned char explicit_of[32768], level_of[32768];

static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **out_) {
    (void)self, (void)iid;
    *out_ = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_count(void *self) {
    (void)self;
    return 1;
}
static HRESULT WINAPI sink_bidi(void *self, DWORD position, DWORD length, DWORD explicit_level, DWORD resolved) {
    DWORD i;
    (void)self;
    if (sink_shown) {
        add_field("  run ", position);
        add_field(" ", length);
        add_field(" ", explicit_level & 0xFF);
        add_field("/", resolved & 0xFF);
        flush();
    }
    for (i = position; i < position + length && i < 32768; i++) {
        explicit_of[i] = (unsigned char)explicit_level;
        level_of[i] = (unsigned char)resolved;
    }
    return sink_failing;
}
static HRESULT WINAPI sink_unused(void *self, DWORD position, DWORD length, const void *a) {
    (void)self, (void)position, (void)length, (void)a;
    add("  sink unused");
    flush();
    return 0;
}
static const void *const SINK_METHODS[] = {(const void *)sink_query, (const void *)sink_count, (const void *)sink_count, (const void *)sink_unused, (const void *)sink_unused, (const void *)sink_bidi, (const void *)sink_unused};
static const void *const *sink = SINK_METHODS;

static HRESULT analyze(const WCHAR *string, DWORD total, DWORD position, DWORD length) {
    source_text = string;
    source_length = total;
    source_locale = (const WCHAR *)L"en-us";
    return SLOT(analyzer, 4, ANALYZEFN)(analyzer, (void *)&source, position, length, (void *)&sink);
}
