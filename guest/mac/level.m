// NSLevelIndicator: the style, range and value it is made with, what the setters keep in each style,
// Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSNumber : NSObject
+ (NSNumber *)numberWithDouble:(double)value;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
@end
@interface NSControl : NSView
- (double)doubleValue;
- (void)setDoubleValue:(double)value;
- (int)intValue;
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (void)setEnabled:(BOOL)flag;
- (BOOL)isContinuous;
- (id)cell;
@end
@interface NSLevelIndicator : NSControl
- (NSUInteger)levelIndicatorStyle;
- (void)setLevelIndicatorStyle:(NSUInteger)style;
- (double)minValue;
- (double)maxValue;
- (void)setMinValue:(double)value;
- (void)setMaxValue:(double)value;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSLevelIndicator *made) {
    printf("%s: style %lu value %.17g in %.17g %.17g int %d string [%s]\n", step, [made levelIndicatorStyle],
           [made doubleValue], [made minValue], [made maxValue], [made intValue], [[made stringValue] UTF8String]);
}

int main(void) {
    [NSApplication sharedApplication];
    static const double values[] = {2, 2.3, 2.5, 3.5, 4.7, -1, 9, 0};
    NSLevelIndicator *first = [[NSLevelIndicator alloc] initWithFrame:(NSRect){50, 230, 200, 20}];
    show("made", first);
    for (NSUInteger style = 0; style < 4; style++) {
        NSLevelIndicator *made = [[NSLevelIndicator alloc] initWithFrame:(NSRect){50, 110, 200, 20}];
        [made setLevelIndicatorStyle:style];
        printf("style %lu\n", style);
        show(" made", made);
        for (int at = 0; at < 8; at++) {
            printf("set %.17g\n", values[at]);
            [made setDoubleValue:values[at]];
            show(" after", made);
        }
        [made setDoubleValue:2.5];
        [made setMaxValue:2];
        show(" max 2", made);
        [made setMaxValue:10];
        show(" max 10", made);
        [made setMinValue:4];
        show(" min 4", made);
        [made setMinValue:20];
        show(" min 20", made);
        [made setMinValue:0];
        [made setMaxValue:5];
    }
    NSLevelIndicator *late = [[NSLevelIndicator alloc] initWithFrame:(NSRect){0, 0, 200, 20}];
    [late setDoubleValue:2.5];
    show("2.5 first", late);
    [late setLevelIndicatorStyle:3];
    show("then rating", late);
    [late setLevelIndicatorStyle:1];
    show("then continuous", late);
    [late setMaxValue:100];
    [late setDoubleValue:42.5];
    show("max 100, 42.5", late);
    [late setLevelIndicatorStyle:2];
    show("then discrete", late);
    return 0;
}
