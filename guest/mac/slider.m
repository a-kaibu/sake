// NSSlider と NSProgressIndicator の値の決まり。出力の行は、macOS の記録 (`golden/appkit-slider.stdout`) の
// 行を順に抜いたものと同じ。SDK のヘッダは使わず、使う形を自分で宣言する。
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
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
@end
@interface NSControl : NSView
- (double)doubleValue;
- (void)setDoubleValue:(double)value;
- (int)intValue;
- (NSString *)stringValue;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
@end
@interface NSSlider : NSControl
- (double)minValue;
- (double)maxValue;
- (void)setMinValue:(double)value;
- (void)setMaxValue:(double)value;
- (NSInteger)numberOfTickMarks;
- (void)setNumberOfTickMarks:(NSInteger)count;
- (void)setAllowsTickMarkValuesOnly:(BOOL)flag;
@end
@interface NSProgressIndicator : NSView
- (double)doubleValue;
- (void)setDoubleValue:(double)value;
- (double)minValue;
- (double)maxValue;
- (void)setMinValue:(double)value;
- (void)setMaxValue:(double)value;
- (BOOL)isIndeterminate;
- (void)setIndeterminate:(BOOL)flag;
- (void)incrementBy:(double)delta;
- (void)startAnimation:(id)sender;
- (void)stopAnimation:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSSlider *made) {
    printf("%s: value %.17g in %.17g %.17g int %d string [%s]\n", step, [made doubleValue], [made minValue],
           [made maxValue], [made intValue], [[made stringValue] UTF8String]);
}

static void bar(const char *step, NSProgressIndicator *made) {
    printf("%s: value %.17g in %.17g %.17g indeterminate %d\n", step, [made doubleValue], [made minValue],
           [made maxValue], [made isIndeterminate]);
}

@interface Probe : NSObject
- (void)moved:(id)sender;
@end
@implementation Probe
- (void)moved:(id)sender {
    show(" in the action", sender);
}
@end

int main(void) {
    [NSApplication sharedApplication];
    Probe *probe = [[Probe alloc] init];
    NSSlider *made = [[NSSlider alloc] initWithFrame:(NSRect){50, 230, 200, 20}];
    show("made", made);
    static const double values[] = {0.75, 0.1, 1.0 / 3.0, -2, 7, 0.5};
    for (int at = 0; at < 6; at++) {
        printf("set %.17g\n", values[at]);
        [made setDoubleValue:values[at]];
        show(" after", made);
    }
    [made setMaxValue:200];
    show("max 200", made);
    [made setDoubleValue:100];
    show("set 100", made);
    [made setMaxValue:50];
    show("max 50", made);
    [made setMaxValue:200];
    show("max 200 again", made);
    [made setMinValue:80];
    show("min 80", made);
    [made setMinValue:300];
    show("min 300", made);
    [made setMinValue:0];
    [made setMaxValue:1];
    NSSlider *ticked = [[NSSlider alloc] initWithFrame:(NSRect){50, 190, 200, 40}];
    [ticked setNumberOfTickMarks:11];
    [ticked setDoubleValue:0.52];
    show("ticks, not only", ticked);
    [ticked setAllowsTickMarkValuesOnly:1];
    show("ticks only", ticked);
    static const double near[] = {0.52, 0.55, 0.5500001, 0.99, 2, -1, 0.5};
    for (int at = 0; at < 7; at++) {
        printf("set %.17g\n", near[at]);
        [ticked setDoubleValue:near[at]];
        show(" after", ticked);
    }
    NSProgressIndicator *progress = [[NSProgressIndicator alloc] initWithFrame:(NSRect){50, 110, 200, 20}];
    bar("progress made", progress);
    [progress setDoubleValue:40];
    bar("set 40 indeterminate", progress);
    [progress startAnimation:0];
    bar("animating", progress);
    [progress stopAnimation:0];
    [progress setIndeterminate:0];
    bar("determinate", progress);
    static const double amounts[] = {0, 50, 100, 150, -5, 2.5};
    for (int at = 0; at < 6; at++) {
        printf("set %.17g\n", amounts[at]);
        [progress setDoubleValue:amounts[at]];
        bar(" after", progress);
    }
    [progress incrementBy:60];
    bar("by 60", progress);
    [progress incrementBy:60];
    bar("by 60 again", progress);
    [progress setMaxValue:200];
    [progress setDoubleValue:150];
    bar("max 200, 150", progress);
    [progress setMaxValue:100];
    bar("max 100", progress);
    static const double wide[] = {1234567.5, 100000, 1000000, 0.0000123456789, 100.5, 123456.7, -0.25};
    [made setMinValue:-10000000];
    [made setMaxValue:10000000];
    for (int at = 0; at < 7; at++) {
        [made setDoubleValue:wide[at]];
        show("wide", made);
    }
    NSSlider *three = [[NSSlider alloc] initWithFrame:(NSRect){0, 0, 200, 40}];
    [three setNumberOfTickMarks:3];
    [three setAllowsTickMarkValuesOnly:1];
    static const double ties[] = {0.25, 0.75, 0.2500001, 0.7499999};
    for (int at = 0; at < 4; at++) {
        [three setDoubleValue:ties[at]];
        printf("three ticks %.17g -> %.17g\n", ties[at], [three doubleValue]);
    }
    [three setMaxValue:10];
    show("three ticks, max 10", three);
    [three setDoubleValue:7.5];
    show("three ticks, 7.5", three);
    [three setMaxValue:20];
    show("three ticks, max 20", three);
    [three setNumberOfTickMarks:6];
    show("six ticks", three);
    [three setNumberOfTickMarks:2];
    show("two ticks", three);
    [three setNumberOfTickMarks:1];
    show("one tick", three);
    [three setNumberOfTickMarks:0];
    show("no ticks", three);
    [three setDoubleValue:3];
    show("no ticks, 3", three);
    NSSlider *empty = [[NSSlider alloc] initWithFrame:(NSRect){0, 0, 200, 20}];
    [empty setMaxValue:-5];
    show("max -5", empty);
    [empty setDoubleValue:-2];
    show("set -2", empty);
    [empty setDoubleValue:7];
    show("set 7", empty);
    NSProgressIndicator *other = [[NSProgressIndicator alloc] initWithFrame:(NSRect){0, 0, 200, 20}];
    [other setDoubleValue:150];
    bar("indeterminate 150", other);
    [other setIndeterminate:0];
    bar("then determinate", other);
    [other setIndeterminate:0];
    bar("determinate again", other);
    [other setMinValue:120];
    bar("min 120", other);
    [other setMaxValue:120];
    bar("max 120", other);
    [other setMinValue:120];
    [other setMaxValue:100];
    [other setDoubleValue:50];
    bar("min 120 max 100, set 50", other);
    [other setDoubleValue:200];
    bar("set 200", other);
    [other setDoubleValue:110];
    bar("set 110", other);
    return 0;
}
