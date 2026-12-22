/*
 * 位置と長さ (IMediaSeeking) の、復号器の出口のピンの面。描き手 (BGI.exe の基底のクラス CPosPassThru) は、つないだこのピンの面へ
 * 渡すので、動画の長さはここが答える。位置を変えることは、流れの初めへ戻すことだけを扱う。
 */

/* TIME_FORMAT_MEDIA_TIME と、分け手が答える能力。 */
static const GUID TIME_FORMAT_MEDIA_TIME = {0x7B785574, 0x8C82, 0x11CF, {0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6}};
#define SEEKING_CAPS 0x37u
#define AM_SEEKING_NO_POSITIONING 0u
#define AM_SEEKING_ABSOLUTE 1u

/* `slot` 番目の方法を、引数の型 `kind` で呼ぶ。 */
#define SEEK(object, slot, kind, ...) (((HRESULT(WINAPI *)kind)SLOT(object, slot))(object, __VA_ARGS__))
#define SEEK_FORMAT(object, slot, format) SEEK(object, slot, (void *, const GUID *), format)
#define SEEK_TIME(object, slot, out) SEEK(object, slot, (void *, TIME *), out)

static HRESULT WINAPI flow_caps(void *self, DWORD *caps) { (void)self; *caps = SEEKING_CAPS; return S_OK; }
static HRESULT WINAPI flow_supports(void *self, const GUID *format) { (void)self; return same(format, &TIME_FORMAT_MEDIA_TIME) ? S_OK : S_FALSE; }
static HRESULT WINAPI flow_format(void *self, GUID *format) { (void)self; *format = TIME_FORMAT_MEDIA_TIME; return S_OK; }
static HRESULT WINAPI flow_length(void *self, TIME *out) { *out = MOVIE_OF(self)->facts.length; return S_OK; }
/* 止まる位置と、終わりまで流した後の位置は、長さの一つ後。 */
static TIME end_of(const MOVIE *movie) { return movie->facts.length + 1; }
static HRESULT WINAPI flow_stop(void *self, TIME *out) { *out = end_of(MOVIE_OF(self)); return S_OK; }
static HRESULT WINAPI flow_set_rate(void *self, double rate) {
    (void)self;
    if (rate != 1.0) { CrtUnsupported("IMediaSeeking", "1 倍でない速さ"); }
    return S_OK;
}
static HRESULT WINAPI flow_rate(void *self, double *rate) { (void)self; *rate = 1.0; return S_OK; }
static HRESULT WINAPI flow_set(void *self, TIME *now, DWORD how, TIME *stop, DWORD until) {
    if (how != AM_SEEKING_ABSOLUTE || now == NULL || *now != 0 || until != AM_SEEKING_NO_POSITIONING) { CrtUnsupported("IMediaSeeking", "流れの初めでない位置へ移すこと"); }
    (void)stop;
    (void)self;
    return S_OK;
}
static HRESULT WINAPI flow_absent(void) {
    CrtUnsupported("IMediaSeeking", "測っていない方法");
    return E_NOTIMPL;
}
static void *const OUT_SEEKING_TABLE[] = {
    (void *)out_query, (void *)part_add, (void *)part_release, (void *)flow_caps, (void *)flow_absent, (void *)flow_supports, (void *)flow_format, (void *)flow_format,
    (void *)flow_supports, (void *)flow_absent, (void *)flow_length, (void *)flow_stop, (void *)flow_absent, (void *)flow_absent, (void *)flow_set,
    (void *)flow_absent, (void *)flow_absent, (void *)flow_set_rate, (void *)flow_rate, (void *)flow_absent,
};
