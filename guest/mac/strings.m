// NSString: the constants clang lays out, the lengths and characters in UTF-16, the two case
// mappings over every code point, and their context. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef unsigned short unichar;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (BOOL)isEqual:(id)other;
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char *)bytes;
- (instancetype)initWithCharacters:(const unichar *)characters length:(NSUInteger)length;
- (NSUInteger)length;
- (unichar)characterAtIndex:(NSUInteger)index;
- (const char *)UTF8String;
- (NSString *)uppercaseString;
- (NSString *)lowercaseString;
- (NSString *)stringByAppendingString:(NSString *)other;
- (BOOL)isEqualToString:(NSString *)other;
@end

int printf(const char *, ...);

static void units(NSString *string) {
    for (NSUInteger i = 0; i < [string length]; i++) printf(" %04x", [string characterAtIndex:i]);
}

static void show(const char *name, NSString *string) {
    if (!string) {
        printf("%s nil\n", name);
        return;
    }
    const char *bytes = [string UTF8String];
    printf("%s %lu [%s]", name, [string length], bytes ? bytes : "(null)");
    units(string);
    printf("\n");
}

// What the capital sigma becomes around a code point: bit 0, final after `c` alone (`cΣ`); bit 1,
// final after a capital and `c` (`ΑcΣ`); bit 2, final before `c` and a capital (`ΑΣcΑ`); bit 3, final
// after a digit and `c` (`1cΣ`), which tells a letter from what the sigma looks past.
static int final_sigma(NSString *string, NSUInteger at) { return [[string lowercaseString] characterAtIndex:at] == 0x03c2; }

static int context(const unichar *one, NSUInteger length) {
    unichar text[6];
    int answer = 0;
    NSUInteger n = 0;
    for (NSUInteger i = 0; i < length; i++) text[n++] = one[i];
    text[n++] = 0x03a3;
    NSString *alone = [[NSString alloc] initWithCharacters:text length:n];
    answer |= final_sigma(alone, [alone length] - 1);
    n = 0;
    text[n++] = 0x0391;
    for (NSUInteger i = 0; i < length; i++) text[n++] = one[i];
    text[n++] = 0x03a3;
    NSString *between = [[NSString alloc] initWithCharacters:text length:n];
    answer |= final_sigma(between, [between length] - 1) << 1;
    n = 0;
    text[n++] = 0x0391;
    text[n++] = 0x03a3;
    for (NSUInteger i = 0; i < length; i++) text[n++] = one[i];
    text[n++] = 0x0391;
    NSString *before = [[NSString alloc] initWithCharacters:text length:n];
    answer |= final_sigma(before, 1) << 2;
    n = 0;
    text[n++] = 0x0031;
    for (NSUInteger i = 0; i < length; i++) text[n++] = one[i];
    text[n++] = 0x03a3;
    NSString *digit = [[NSString alloc] initWithCharacters:text length:n];
    answer |= final_sigma(digit, [digit length] - 1) << 3;
    return answer;
}

int main(void) {
    @autoreleasepool {
        NSString *ascii = @"Hello, World";
        show("ascii", ascii);
        show("upper", [ascii uppercaseString]);
        show("lower", [ascii lowercaseString]);
        show("empty", @"");
        show("wide", @"ß ﬁ İ ǅ ΟΔΟΣ Σ ｗ 😀 é é");
        show("wide-upper", [@"ß ﬁ İ ǅ ΟΔΟΣ Σ ｗ 😀 é é" uppercaseString]);
        show("wide-lower", [@"ß ﬁ İ ǅ ΟΔΟΣ Σ ｗ 😀 é é" lowercaseString]);
        show("sigma", [@"Σ ΣΑ ΑΣ ΑΣ. ΑΣΑ Α'Σ ΑΣ'Α" lowercaseString]);
        show("sigma-0", [@"ΑΣ'" lowercaseString]);
        show("sigma-1", [@"ΑΣ' " lowercaseString]);
        show("sigma-2", [@"ΑΣ'1" lowercaseString]);
        show("sigma-3", [@"ΑΣ''Α" lowercaseString]);
        show("sigma-4", [@"'Σ" lowercaseString]);
        show("sigma-5", [@"''Σ" lowercaseString]);
        show("sigma-6", [@"1'Σ" lowercaseString]);
        show("sigma-7", [@"Α'1Σ" lowercaseString]);
        show("sigma-8", [@"Α1'Σ" lowercaseString]);
        show("sigma-9", [@"Σ'" lowercaseString]);
        show("sigma-10", [@"' Σ" lowercaseString]);
        show("sigma-11", [@"ΑΣ\u0307 " lowercaseString]);
        show("sigma-12", [@"İ\u0307Σ" lowercaseString]);
        show("sigma-13", [@"ΑΣİ" lowercaseString]);
        show("sigma-14", [@"ΣΣ" lowercaseString]);
        show("sigma-15", [@"ΣΣΣ" lowercaseString]);
        show("sigma-16", [@"Σ'Σ" lowercaseString]);
        show("sigma-17", [@"ΑΣ 'Α" lowercaseString]);
        show("sigma-18", [@"𐐀'Σ" lowercaseString]);
        show("sigma-19", [@"Α\u0301Σ\u0301Α" lowercaseString]);
        show("sigma-20", [@"İ'Σ" lowercaseString]);
        show("sigma-21", [@"İİΣ" lowercaseString]);
        show("sigma-22", [@"İ'İΣ" lowercaseString]);
        show("sigma-23", [@"1İ̇Σ" lowercaseString]);
        show("sigma-24", [@"ΑİΑΣ" lowercaseString]);
        show("sigma-25", [@"İ 'Σ" lowercaseString]);
        show("sigma-26", [@"ΑΣ'İ" lowercaseString]);
        show("sigma-27", [@"'ΣΑ" lowercaseString]);
        show("sigma-28", [@"'Σ'" lowercaseString]);
        show("sigma-29", [@"İΣ" lowercaseString]);
        show("sigma-30", [@"ΑİΣ" lowercaseString]);
        show("sigma-31", [@"1İΣ" lowercaseString]);
        show("sigma-32", [@"İΣ " lowercaseString]);
        show("sigma-33", [@"İΣΑ" lowercaseString]);
        show("sigma-34", [@"İİΣ " lowercaseString]);
        show("sigma-35", [@"İ̇İΣ" lowercaseString]);
        show("sigma-36", [@"İAB" lowercaseString]);
        show("sigma-37", [@"İİAB" lowercaseString]);
        show("sigma-38", [@"AİΣB" lowercaseString]);
        show("sigma-39", [@"İΣΣ" lowercaseString]);
        show("sigma-40", [@"İİİΣ" lowercaseString]);
        show("sigma-41", [@"ßİΣ" lowercaseString]);
        show("nul", @"a\0b");
        show("utf8", [NSString stringWithUTF8String:"caf\xc3\xa9"]);
        show("bad-utf8", [NSString stringWithUTF8String:"a\xff" "b"]);
        show("append", [ascii stringByAppendingString:@"!"]);
        printf("equal %d %d %d %d\n", [ascii isEqualToString:@"Hello, World"], [ascii isEqualToString:@"hello, world"],
               [@"\u00e9" isEqualToString:@"e\u0301"], [ascii isEqual:[[ascii stringByAppendingString:@""] lowercaseString]]);
        static const unichar lone[] = {0x61, 0xd800, 0x62};
        show("lone", [[NSString alloc] initWithCharacters:lone length:3]);
    }
    for (unsigned block = 0; block < 0x1100; block++) {
        @autoreleasepool {
            for (unsigned c = block * 256; c < block * 256 + 256; c++) {
                if (c >= 0xd800 && c < 0xe000) continue;
                unichar pair[2];
                NSUInteger length = 1;
                if (c < 0x10000) {
                    pair[0] = c;
                } else {
                    pair[0] = 0xd800 + ((c - 0x10000) >> 10);
                    pair[1] = 0xdc00 + ((c - 0x10000) & 0x3ff);
                    length = 2;
                }
                NSString *one = [[NSString alloc] initWithCharacters:pair length:length];
                NSString *upper = [one uppercaseString];
                NSString *lower = [one lowercaseString];
                if (![upper isEqualToString:one]) {
                    printf("U %x", c);
                    units(upper);
                    printf("\n");
                }
                if (![lower isEqualToString:one]) {
                    printf("L %x", c);
                    units(lower);
                    printf("\n");
                }
            }
        }
    }
    // runs of code points with the same answers: `S first last bits`
    unsigned first = 0, last = 0;
    int current = -1;
    for (unsigned block = 0; block < 0x1100; block++) {
        @autoreleasepool {
            for (unsigned c = block * 256; c < block * 256 + 256; c++) {
                if (c >= 0xd800 && c < 0xe000) continue;
                unichar pair[2];
                NSUInteger length = 1;
                if (c < 0x10000) {
                    pair[0] = c;
                } else {
                    pair[0] = 0xd800 + ((c - 0x10000) >> 10);
                    pair[1] = 0xdc00 + ((c - 0x10000) & 0x3ff);
                    length = 2;
                }
                int bits = context(pair, length);
                if (bits != current) {
                    if (current >= 0) printf("S %x %x %d\n", first, last, current);
                    first = c;
                    current = bits;
                }
                last = c;
            }
        }
    }
    printf("S %x %x %d\n", first, last, current);
    printf("done\n");
    return 0;
}
