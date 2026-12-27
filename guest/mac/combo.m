// 選ぶ欄 (`NSComboBox`)。選ぶ・文字を入れるときの値と、一覧を開いて選ぶ動きは macOS の記録 (kikizake `mac/objc/golden/appkit-combo.stdout`)。
// SDK のヘッダは使わず、使う形を自分で宣言する。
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
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (void)setTitle:(NSString *)title;
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
@end
@interface NSComboBox : NSView
- (void)addItemWithObjectValue:(id)value;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (void)selectItemAtIndex:(NSInteger)index;
- (NSInteger)indexOfSelectedItem;
- (NSInteger)numberOfItems;
- (id)objectValueOfSelectedItem;
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
- (void)setEditable:(BOOL)editable;
- (BOOL)isEditable;
- (BOOL)isSelectable;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)mask backing:(NSUInteger)backing defer:(BOOL)flag;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end

int printf(const char *, ...);
int fflush(void *);

static NSComboBox *combo;

static void show(const char *when) {
    id object = [combo objectValueOfSelectedItem];
    printf("%s: index %ld items %ld value [%s] object [%s] editable %d selectable %d\n", when, [combo indexOfSelectedItem], [combo numberOfItems],
           [[combo stringValue] UTF8String], object == 0 ? "nil" : [object UTF8String], [combo isEditable], [combo isSelectable]);
    fflush(0);
}

@interface Target : NSObject
@end
@implementation Target
// (一覧から選んでも呼ばれない)
- (void)changed:(id)sender {
    printf("changed\n");
    fflush(0);
}
- (void)report:(id)sender {
    show("report");
}
@end

int main(void) {
    [NSApplication sharedApplication];
    Target *target = [[Target alloc] init];
    combo = [[NSComboBox alloc] initWithFrame:(NSRect){10, 260, 121, 26}];
    show("made");
    [combo addItemWithObjectValue:@"item1"];
    [combo addItemWithObjectValue:@"item2"];
    [combo addItemWithObjectValue:@"item3"];
    [combo setTarget:target];
    [combo setAction:@selector(changed:)];
    show("filled");
    [combo selectItemAtIndex:1];
    show("selected 1");
    [combo setStringValue:@"item3"];
    show("typed an item");
    [combo setStringValue:@"other"];
    show("typed other");
    [combo selectItemAtIndex:0];
    [combo setEditable:0];
    show("not editable");
    [combo setEditable:1];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    [[window contentView] addSubview:combo];
    [[window contentView] addSubview:[NSButton buttonWithTitle:@"Report" target:target action:@selector(report:)]];
    [window setIsVisible:1];
    [[NSApplication sharedApplication] run];
    return 0;
}
