// NSString: the constant cases of strings.m, without its sweeps over every code point. Each line it
// writes is the line of the same name in golden/strings.stdout.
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
    }
    return 0;
}
