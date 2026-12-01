# خطة إصلاح نافذة كتابة الرسائل (Compose) — الموضع والحجم والسحب

> **الحالة:** خطة للتنفيذ، لم يُعدَّل أي كود بعد.
> **النطاق:** موضع Compose وحجمه عند الفتح، وسلاسة السحب والتحجيم. ملف مستقل عن بقية الخطط.
> **الملف النهائي:** يُنسخ إلى `docs/composewindow.md`.
> **التاريخ:** 2026-12-01
> **الأساس:** قراءة `compose-dialog.tsx` و`ui/dialog.tsx` و`styles.css` و`tauri.conf.json` وتحليل لقطة الشاشة المرفقة. **لم أشغّل التطبيق** (لا متصفح في بيئتي)، فالتشخيص من الكود ومن هندسة الصورة.

---

## 0. قواعد العمل للوكيل

1. نفّذ **مرحلة واحدة فقط** ثم اكتب تقريراً قصيراً (ما تغيّر، ما نجح) و**توقف** حتى يقول المستخدم «التالي».
2. اقرأ `AGENTS.md` و`README.md` §13 و§4.4 قبل التعديل؛ الأولوية لهما عند التعارض.
3. **لا تغيّر أي شيء في Rust ولا الخدمات ولا منطق الإرسال والمسودات والمرفقات والتنسيق.** التغيير في «غلاف النافذة» (الموضع والحجم والسحب) فقط، وكل ما بداخلها (الحقول، شريط التنسيق، المحرر، التذييل) يبقى كما هو.
4. **ممنوع** أن تعتمد على التغلب على أصناف Tailwind الموضعية بقواعد CSS مضادة (هذا ما فشل). الحل: **آلية تموضع واحدة**.
5. لا حالة React أثناء السحب/التحجيم (لا `setState` عند كل حركة)؛ الكتابة المباشرة على الـ DOM داخل `requestAnimationFrame`، و`setState` مرة واحدة عند الإفلات.
6. المنطق الخالص (الهندسة) في ملف مستقل قابل للاختبار.
7. لا تشغّل التطبيق؛ التجربة اليدوية للمستخدم عبر `npm run tauri dev`.
8. المعلومة الناقصة: اسأل المستخدم.

---

## 1. الهدف

1. تفتح النافذة **دائماً في منتصف النافذة** وبحجم افتراضي مناسب (680×660، ويصغَّر ليتسع للشاشة مع هامش 8px)، في كل مرة وفي كل حجم لنافذة التطبيق.
2. يستطيع المستخدم **تحريكها وتحجيمها** أثناء الكتابة بسلاسة.
3. **لا يُحفظ** موضعها ولا حجمها: عند الإغلاق وإعادة الفتح تعود للمنتصف بالحجم الافتراضي.
4. لا يمكن أبداً أن يخرج عنوان النافذة (مقبض السحب) من الشاشة.
5. السحب والتحجيم يتوقفان فوراً عند ترك الزر، حتى لو تُرك خارج نافذة التطبيق.
6. لا تغيير في أي وظيفة داخل النافذة.

### خارج النطاق

- حفظ الموضع/الحجم بين المرات أو التشغيلات (مرفوض صراحةً).
- جعلها غير مانعة (non-modal) كما في Gmail. **الوضع الحالي (modal مع تعتيم) يبقى**؛ يُسأل المستخدم لاحقاً إن أراد غير ذلك.
- تصغير النافذة إلى شريط سفلي (minimize)، وتعدد النوافذ.
- السحب/التحجيم بالكيبورد.
- معالجة سلوك الإغلاق الحالي (Escape أو النقر على التعتيم يغلقان دون تأكيد).

---

## 2. التشخيص (لماذا تظهر النافذة هكذا؟)

### 2.1 لقطة الشاشة: «مركز مزدوج»

في اللقطة (نافذة التطبيق 1772×972) يقع **الزاوية السفلية اليمنى للنافذة بالضبط في مركز الشاشة (886, 486)**، وتُقصّ حافتها العلوية واليسرى خارج الشاشة، فلا يظهر العنوان ولا الحقول (يظهر فقط المحرر الأبيض والتذييل: Send / Save draft). هذه بصمة معروفة: إذا كان `left/top` محسوبين أصلاً للتوسيط (`x = (W_screen - w)/2`) **وما زال** `translate(-50%, -50%)` مطبقاً، فإن الحافة اليمنى = `x + w/2 = W_screen/2` والسفلى = `H_screen/2` **مهما كان حجم النافذة**. وهذا يطابق اللقطة تماماً.

النتيجة العملية: العنوان (وهو مقبض السحب الوحيد) يقع خارج الشاشة، فلا يمكن سحب النافذة؛ ومقبض التحجيم السفلي الأيمن يقع قرب منتصف الشاشة، فكل محاولة تحريك تتحول إلى تحجيم. وهذا هو «يعلق ثم يتحرك بشكل غريب».

### 2.2 السبب البنيوي: آليتا تموضع تتصارعان

- `DialogContent` المشترك (`ui/dialog.tsx`) يفرض أصناف Tailwind: `fixed left-[50%] top-[50%] translate-x-[-50%] translate-y-[-50%] w-[calc(100%-32px)] max-w-lg`.
- `compose-dialog.tsx` يضيف فوقها آلية ثانية: متغيرات `--compose-x/y/width/height` وصنف `.compose-floating` الذي يضع `left/top` ويحاول إلغاء الـ `translate` بـ `translate: none; transform: none`.
- الآلية الثانية لا تعمل إلا بعد أن يضبط `useEffect` الحالة `rect` **بعد** أول رسم (أول إطار بلا `rect`)، فيحدث قفز/وميض عند الفتح.
- لم أستطع تحديد سبب عدم تغلّب `translate: none` في البناء الفعلي دون تشغيل التطبيق (Tailwind 4.3.5 وtw-animate-css 1.4.0). **الحل المقترح لا يعتمد على معرفته**: يُحذف الصراع من أصله (§4).

### 2.3 أسباب عدم السلاسة (الكود الحالي في `compose-dialog.tsx` ~531–630)

| # | السبب | الأثر |
|---|---|---|
| 1 | مستمعو `pointermove/up` على `window` **بلا `setPointerCapture` وبلا فحص `event.buttons`** | إن أُفلت الزر خارج الـ WebView (النافذة بلا إطار `decorations:false` وبها شريط عنوان مخصص) قد يضيع `pointerup` فتبقى «الحركة» نشطة وتتبع النافذة المؤشر دون ضغط |
| 2 | الحركة بتغيير `left/top` (+ `width/height`) عبر متغيرات CSS | تخطيط (layout) كامل في كل إطار بدل التركيب على الـ GPU (`transform`) |
| 3 | بداية الحركة بقياس `getBoundingClientRect()` | أثناء أنيميشن الفتح (`zoom-in-95`, 200ms) القياس مصغّر 95% فيقفز الحجم عند الإمساك مبكراً |
| 4 | `container-type: inline-size` + استعلامات حاوية لشريط التنسيق | إعادة تقييم عند كل إطار تحجيم (مقبولة، لكن تُضاف إلى الكلفة) |
| 5 | تعتيم بـ `backdrop-filter: blur(3px)` وظل كبير `--shadow-float` على عنصر متحرك | كلفة رسم زائدة أثناء الحركة |
| 6 | مقبض تحجيم واحد (الزاوية السفلية اليمنى) | تحجيم النافذة الموسّطة صعب (تنمو لجهة واحدة فقط) |
| 7 | أنيميشن الفتح/الإغلاق بالـ `transform` (من tw-animate) على العنصر نفسه الذي نحرّكه بالـ `transform` | تداخل محتمل مع التموضع |

---

## 3. الوضع الحالي — حقائق مؤكدة من الكود

| العنصر | السلوك الآن | المرجع |
|---|---|---|
| الغلاف | `Dialog` + `DialogContent` المشترك، الصنفان `compose-dialog` و`compose-floating` | `compose-dialog.tsx` ~917 |
| الثوابت | افتراضي 680×660، أدنى 380×420، هامش 8 | ~203 |
| الحالة | `rect` (`useState`) و`gesture` و`gestureRef`، تُضبط عند الفتح في `useEffect` ثم تُعاد استخدامها في المرات التالية | ~434، ~513 |
| السحب | `onPointerDown` على `.compose-heading` | ~935 |
| التحجيم | مقبض واحد `.compose-resize` أسفل اليمين | ~1553 |
| زر الإغلاق | يأتي من `DialogContent` المشترك (X مطلق أعلى اليمين) | `ui/dialog.tsx` |
| CSS | `.compose-dialog` (+ `max-width: 680px`) و`.compose-dialog.compose-floating` و`.compose-gesture` و`.compose-resize` | `styles.css` ~2651–2740 |
| المحرر | `.compose-editor { max-height: 40vh; min-height: 150px }` (يُلغى فقط داخل `.compose-floating`) | `styles.css` ~2886 |
| نافذة التطبيق | `decorations:false`، الحد الأدنى 960×640، الافتراضي 1280×840 | `tauri.conf.json` |
| الإغلاق | `onOpenChange={setComposeOpen}`: Escape أو النقر على التعتيم يغلقان مباشرة | ~917 |
| نص README | «The compose window is a floating panel…» | `README.md` §4.4 ~414 |

---

## 4. القرارات المعمارية

1. **غلاف جديد بلا أصناف موضعية من Tailwind:** استخدم `DialogPortal` و`DialogOverlay` (المصدّرين من `ui/dialog.tsx`) و`DialogPrimitive.Content` من `@radix-ui/react-dialog` مباشرة، بصنف `compose-dialog compose-window`. لا `DialogContent` المشترك (لتجنب أصناف `left-[50%] translate…` وزر X المطلق).
2. **التوسيط بلا JavaScript وبلا `transform`:**
   ```css
   position: fixed; inset: 0; margin: auto;
   width: min(680px, calc(100vw - 16px));
   height: min(660px, calc(100dvh - 16px));
   ```
   عنصر `fixed` بحجم صريح مع `inset:0` و`margin:auto` يتوسط تلقائياً، ويبقى متوسطاً مع أي تغيير في حجم نافذة التطبيق. لا حالة ولا `useEffect` ولا وميض.
3. **حالة «محرّكة» (`moved`)** فقط بعد أول سحب/تحجيم: `inset:auto; margin:0; left:0; top:0; width; height; transform: translate3d(x, y, 0)`. الحركة بالـ `transform` (تركيب GPU)، والتحجيم بـ `width/height` (+ `transform` عند التحجيم من الأعلى/اليسار).
4. **لا حفظ:** `moved` حالة داخل المكوّن تُصفَّر عند كل فتح (وعند الإغلاق). لا `localStorage`.
5. **الأنيميشن:** فتح بتلاشٍ فقط (`opacity`، 120ms) بـ `@keyframes` خاص، **بدون `transform`** وبدون أصناف `animate-in/zoom-in` ولا أنيميشن إغلاق. هكذا لا يتداخل مع التموضع ولا يؤثر على القياس.
6. **السحب بـ Pointer Capture:** عند `pointerdown` استدعِ `setPointerCapture(pointerId)` على عنصر المقبض، واستمع على العنصر نفسه لـ `pointermove` و`pointerup` و`pointercancel` و`lostpointercapture`. وفي `pointermove` إن كان `event.buttons === 0` أنهِ الحركة فوراً.
7. **القياس:** عند بداية الحركة خذ `getBoundingClientRect()` (لا توجد الآن أنيميشن `transform` فالقياس سليم)، وطبّق فوراً القيم نفسها على العنصر قبل أول تحريك فلا قفزة.
8. **القيود:** النافذة كلها داخل الشاشة بهامش 8px؛ وإن كانت أكبر من الشاشة تُثبَّت عند الهامش. `y ≥ 8` دائماً، فلا يخرج العنوان.
9. **التحجيم من الحواف والزوايا الثمانية**، والحافة المقابلة ثابتة، مع حدود دنيا 380×420 (تصغَّر على الشاشات الضيقة) وحد أقصى = الشاشة بهامش.
10. **إعادة الضبط:** نقر مزدوج على العنوان يعيد النافذة إلى المنتصف بالحجم الافتراضي (`moved = null`).
11. **التعتيم:** يبقى (modal)، لكن بصنف `compose-overlay` يلغي `backdrop-filter` (تعتيم بلون فقط).
12. **زر الإغلاق:** `DialogPrimitive.Close` داخل العنوان (يمين)، بنفس الشكل الحالي، ويُستثنى من بدء السحب (الدالة `beginMove` تتجاهل الأزرار أصلاً).

---

## 5. المرحلة 0 — خط الأساس (بلا تعديل ملفات)

```text
npm run typecheck
npm run lint
npm test
```

أبلِغ بالنتائج. اختيارياً، إن أرسل المستخدم نتيجة هذا الأمر من وحدة تحكم أدوات المطور (Ctrl+Shift+I) والنافذة مفتوحة، أرفقها بتقريرك (لتأكيد التشخيص §2.1، لا لتغيير الخطة):

```js
const el = document.querySelector('.compose-dialog'); const cs = getComputedStyle(el);
console.log({ translate: cs.translate, transform: cs.transform, left: cs.left, top: cs.top,
  width: cs.width, height: cs.height, rect: JSON.stringify(el.getBoundingClientRect()),
  vw: innerWidth, vh: innerHeight, dpr: devicePixelRatio, cls: el.className });
```

---

## 6. المرحلة 1 — الهندسة الخالصة + اختباراتها

**ملفات جديدة:** `src/components/mail/compose-geometry.ts` و`compose-geometry.test.ts`، و`src/test/setup.ts` إن لم يوجد (`import "@testing-library/jest-dom/vitest";`).

```ts
export type Rect = { x: number; y: number; width: number; height: number };
export type Size = { width: number; height: number };
export type Edge = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

export const MARGIN = 8;
export const DEFAULT_WIDTH = 680;
export const DEFAULT_HEIGHT = 660;
export const MIN_WIDTH = 380;
export const MIN_HEIGHT = 420;

/** The size a freshly opened window gets: the default, shrunk to fit the viewport. */
export function defaultSize(viewport: Size): Size;

/** The rectangle that centres `size` in the viewport. */
export function centerRect(size: Size, viewport: Size): Rect;

/** Keeps a panel fully inside the viewport (MARGIN all round). Never above the top margin. */
export function fitRect(rect: Rect, viewport: Size): Rect;

/** Moves by (dx, dy) from `start`, then fits. */
export function moveRect(start: Rect, dx: number, dy: number, viewport: Size): Rect;

/**
 * Drags one edge or corner. The opposite edge stays where it is; the size never
 * drops below the minimum (itself capped to the viewport) or exceeds the viewport.
 */
export function resizeRect(start: Rect, edge: Edge, dx: number, dy: number, viewport: Size): Rect;
```

(الأجسام تُكتب كاملة.)

### اختبارات

- `defaultSize`: شاشة كبيرة → 680×660؛ شاشة 960×640 → 680×624؛ شاشة صغيرة جداً (500×400) → لا تتجاوز الشاشة ناقص الهامش.
- `centerRect`: المركز يطابق مركز الشاشة تماماً.
- `moveRect`: لا يخرج من أي حافة (هامش 8)، ويبقى `y ≥ 8` حتى لو سُحب فوق الشاشة؛ نافذة أكبر من الشاشة تُثبَّت على الهامش.
- `resizeRect` لكل حافة وزاوية: الحافة المقابلة لا تتحرك (قارن `x+width` عند `w` و`y+height` عند `n`...)؛ احترام الحد الأدنى (لا تنقلب)؛ الحد الأقصى = الشاشة؛ التحجيم من اليسار/الأعلى يغيّر `x`/`y` بقدر ما يغيّر الحجم؛ لا خروج عن الهامش.
- `fitRect` بعد تصغير الشاشة: يعيد النافذة إلى الداخل ويصغّرها إن لزم.
- مدخلات متطرفة (`dx` ضخم، ±)، وشاشة أصغر من الحد الأدنى: لا `NaN` ولا قيم سالبة للحجم.

**ينتهي عندما:** `npm run typecheck` و`lint` و`test` تنجح. **توقف وأبلِغ.**

---

## 7. المرحلة 2 — الغلاف الجديد: توسيط بالـ CSS + سحب سلس

**ملف جديد:** `src/components/mail/use-compose-window.ts`.
**تعديل:** `compose-dialog.tsx`، `styles.css`.

### 7.1 `use-compose-window.ts` (الخطاف)

```ts
export function useComposeWindow(open: boolean): {
  windowRef: RefObject<HTMLDivElement>;
  /** Inline style for the moved state; undefined while the window is centred by CSS. */
  style: CSSProperties | undefined;
  moved: boolean;
  gesturing: boolean;
  /** Props for the heading (move) and for each resize handle. */
  handleProps: (mode: "move" | Edge) => {
    onPointerDown: (event: React.PointerEvent<HTMLElement>) => void;
    onDoubleClick?: () => void; // move only: reset to centre
  };
};
```

السلوك:

1. حالة `moved: Rect | null`. تُصفَّر عند `open === false` (وعند الفتح) → **لا تذكّر**.
2. `onPointerDown`: تجاهل غير الزر الأيسر؛ `event.preventDefault()`؛ `event.currentTarget.setPointerCapture(event.pointerId)`؛ قِس `windowRef.current.getBoundingClientRect()` → `start`؛ **طبّق فوراً** على العنصر القيم الصريحة (`inset:auto; margin:0; left:0; top:0; width; height; transform: translate3d(...)`) كي لا تحدث قفزة عند الخروج من وضع التوسيط؛ سجّل `gestureRef` (الوضع، نقطة البداية، `start`)؛ أضف الأحداث (`pointermove`, `pointerup`, `pointercancel`, `lostpointercapture`) **على `event.currentTarget`** واحذفها عند الانتهاء؛ فعّل `gesturing` (state مرة واحدة لتغيير الصنف/المؤشر).
3. `pointermove`: إن `event.buttons === 0` → أنهِ فوراً. احسب `next` عبر `moveRect`/`resizeRect` بحدود `{ width: innerWidth, height: innerHeight }`، وخزّنه في `pending`، واطلب `requestAnimationFrame` واحداً فقط (لا تتراكم الإطارات) يكتب على `windowRef.current.style` (`transform`, و`width/height` عند التحجيم). **لا `setState`.**
4. الانتهاء (`pointerup`/`cancel`/`lostpointercapture`/`buttons===0`): ألغِ الإطار المعلّق، اكتب آخر قيمة، `releasePointerCapture` إن لزم، `setMoved(final)` مرة واحدة، `gesturing=false`.
5. `window.resize`: إن كان `moved` غير فارغ → `setMoved(fitRect(moved, viewport))`؛ وإن لم يكن (متوسطة بالـ CSS) فلا شيء.
6. `style` عند `moved`: القيم نفسها التي كتبها الخطاف على العنصر (حتى لا تتعارض مع الكتابة المباشرة).
7. `onDoubleClick` على العنوان: `setMoved(null)` وأزل الأنماط المباشرة المكتوبة على العنصر.

### 7.2 `compose-dialog.tsx`

- احذف: الثوابت `COMPOSE_*`، `ComposeRect`، `ComposeGesture`، `clamp`، `defaultComposeRect`، `fitComposeRect`، حالات `rect`/`gesture`/`gestureRef`، الـ `useEffect`ات الثلاثة الخاصة بالمقاس والحركة، `beginGesture`، `beginMove`.
- لا تحذف `dialogRef` إن كان يُستخدم لشيء آخر (راجع الاستخدامات)؛ استبدله بـ `windowRef` من الخطاف إن كان للموضع فقط.
- الغلاف:

```tsx
<Dialog open={composeOpen} onOpenChange={setComposeOpen}>
  <DialogPortal>
    <DialogOverlay className="compose-overlay" />
    <DialogPrimitive.Content
      ref={windowRef}
      className={`compose-dialog compose-window${moved ? " compose-moved" : ""}${gesturing ? " compose-gesture" : ""}`}
      style={style}
      aria-describedby="compose-description"
    >
      <div className="compose-heading" {...handleProps("move")}>
        <DialogTitle>{composeMode}</DialogTitle>
        <DialogPrimitive.Close className="compose-close" aria-label="Close">
          <X />
        </DialogPrimitive.Close>
      </div>
      {/* ...الباقي كما هو بلا تغيير... */}
      <div className="compose-resize" aria-hidden="true" {...handleProps("se")} />
    </DialogPrimitive.Content>
  </DialogPortal>
</Dialog>
```
(استورد `DialogPrimitive` من `@radix-ui/react-dialog` و`DialogPortal`/`DialogOverlay` من `@/components/ui/dialog`. لا تغيّر `ui/dialog.tsx` فهو مستخدم في بقية التطبيق.)

- حافظ على `compose-sending` وكل ما بعد العنوان دون تغيير.

### 7.3 `styles.css`

- **احذف**: `.compose-dialog.compose-floating { … }` ومتغيرات `--compose-*`، وسطري `max-width: 680px` و`max-height` من `.compose-dialog`.
- **أضف/عدّل:**

```css
.compose-overlay { backdrop-filter: none; background: var(--overlay); }

.compose-window {
  position: fixed;
  inset: 0;
  margin: auto;                       /* centred by the browser: no transform, no JS */
  z-index: 50;
  width: min(680px, calc(100vw - 16px));
  height: min(660px, calc(100dvh - 16px));
  min-width: min(380px, calc(100vw - 16px));
  min-height: min(420px, calc(100dvh - 16px));
  background: var(--background);
  border: 1px solid var(--border);
  animation: compose-in 120ms ease-out;   /* opacity only: never touches transform */
}
.compose-window.compose-moved {
  inset: auto;
  margin: 0;
  left: 0;
  top: 0;                             /* x / y come from the inline translate3d */
}
.compose-window.compose-gesture {
  will-change: transform;
  user-select: none;
  box-shadow: 0 6px 18px rgb(0 0 0 / 18%);   /* a cheaper shadow while it moves */
}
@keyframes compose-in { from { opacity: 0; } }
@media (prefers-reduced-motion: reduce) { .compose-window { animation: none; } }

.compose-window .compose-editor { max-height: none; min-height: 0; }
.compose-heading { position: relative; }
.compose-close {
  margin-left: auto;
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 6px;
  color: var(--muted-foreground);
  opacity: 0.8;
  cursor: pointer;
}
.compose-close:hover { opacity: 1; background: color-mix(in srgb, var(--foreground) 8%, transparent); }
.compose-close svg { width: 16px; height: 16px; }
```
- `.compose-dialog` يبقى للتخطيط الداخلي (عمود flex، `padding:0`، `overflow: clip`، `container`، `transition: none`...). تحقق أن `box-shadow` و`border-radius` لا يتعارضان مع الجديد (الإبقاء على قيمة واحدة).
- إن كان `.compose-heading` يُظهر الآن X المشترك مرتين فاحذف أي بقايا.

### 7.4 معايير القبول

- [ ] `npm run typecheck` و`lint` و`test` و`build` تنجح.
- [ ] **تفتح النافذة في المنتصف تماماً وبالحجم الكامل** (العنوان والحقول ظاهرة) عند: النافذة الافتراضية 1280×840، الحد الأدنى 960×640، والتكبير الأقصى.
- [ ] لا وميض ولا قفزة عند الفتح، ولا تغيّر موضعها عند تغيير حجم نافذة التطبيق قبل أن يحركها المستخدم.
- [ ] سحب العنوان سلس بلا تأخر، ولا تقفز النافذة عند بداية الإمساك (حتى لو أُمسكت خلال أول 150ms).
- [ ] لا تخرج النافذة من أي حافة (هامش 8px)، ولا يختفي العنوان أبداً.
- [ ] **إفلات الزر خارج نافذة التطبيق** (اسحب إلى سطح المكتب وأفلت) يوقف الحركة، ولا تتبع النافذة المؤشر بعد العودة دون ضغط.
- [ ] نقر مزدوج على العنوان يعيدها إلى المنتصف.
- [ ] إغلاق ثم فتح (جديدة، رد، إعادة توجيه، تعديل مسودة) → دائماً في المنتصف بالحجم الافتراضي.
- [ ] زر الإغلاق وEscape يعملان كما كانا، ولا يبدأ الضغط على X سحباً.
- [ ] التنسيق والمرفقات والإرسال والمسودات وطبقة «Sending message…» كلها تعمل كما كانت.

**توقف وأبلِغ.**

---

## 8. المرحلة 3 — التحجيم من كل الحواف + الصقل + التوثيق

### 8.1 المقابض الثمانية

أضف داخل `DialogPrimitive.Content` (بعد المقبض الحالي أو بدلاً منه) ثمانية عناصر `div.compose-handle.compose-handle-<edge>` مع `aria-hidden="true"` و`{...handleProps(edge)}`:

```css
.compose-handle { position: absolute; z-index: 3; touch-action: none; }
.compose-handle-n  { top: -3px;    left: 12px;  right: 12px;  height: 6px;  cursor: ns-resize; }
.compose-handle-s  { bottom: -3px; left: 12px;  right: 12px;  height: 6px;  cursor: ns-resize; }
.compose-handle-e  { right: -3px;  top: 12px;   bottom: 12px; width: 6px;   cursor: ew-resize; }
.compose-handle-w  { left: -3px;   top: 12px;   bottom: 12px; width: 6px;   cursor: ew-resize; }
.compose-handle-ne { top: -3px;    right: -3px;  width: 14px; height: 14px; cursor: nesw-resize; }
.compose-handle-nw { top: -3px;    left: -3px;   width: 14px; height: 14px; cursor: nwse-resize; }
.compose-handle-se { bottom: -3px; right: -3px;  width: 14px; height: 14px; cursor: nwse-resize; }
.compose-handle-sw { bottom: -3px; left: -3px;   width: 14px; height: 14px; cursor: nesw-resize; }
```
- `overflow: clip` على النافذة يقصّ جزءاً من المقابض الخارجة (-3px)؛ إن حدث فاجعل المقابض بـ `0` داخل الحدود بدل `-3px`.
- المقبض `se` الحالي (`.compose-resize` مع الخطين المائلين) يبقى كعلامة بصرية فقط (يُدمج مع `.compose-handle-se`).
- قم بتخطي مقبض الحافة العلوية عند التعارض مع زر الإغلاق (الزر داخل العنوان بهامش ≥ 12px فلا تعارض).

### 8.2 الصقل

1. المؤشر: `grab` على العنوان و`grabbing` أثناء الحركة (موجودان؛ تأكد أنهما يعملان مع الصنف الجديد).
2. تأكد أن شريط التنسيق (استعلامات الحاوية) لا يومض أثناء التحجيم؛ إن ظهر وميض فاحفظ آخر عرض مكتوب ولا تعِد الكتابة إن لم يتغير.
3. الوضع الداكن: الحدود والظل مقروءان (متغيرات الألوان فقط).
4. النوافذ المنبثقة داخل Compose (الخط، الحجم، اللون، الإيموجي، الروابط): تحقق أنها لا تُقصّ عند حافة النافذة بسبب `overflow: clip` (سلوك قائم؛ أبلِغ إن زادت المشكلة).

### 8.3 التوثيق

| الملف | ما يُضاف |
|---|---|
| `README.md` §4.4 | استبدال فقرة «floating panel» بالوصف الجديد: تفتح في المنتصف دائماً، تُحرَّك بسحب العنوان، تُحجَّم من أي حافة/زاوية، نقر مزدوج على العنوان يعيد التوسيط، **لا يُحفظ الموضع ولا الحجم** |
| `README.md` §2 | ملفا `compose-geometry.ts` و`use-compose-window.ts` في شجرة المصدر |
| `README.md` §11 | الحدود: لا حفظ للموضع، المودال يبقى معتماً، لا تحريك بالكيبورد |
| `README.md` §14 | مدخل تغيير بالتاريخ |
| `AGENTS.md` | قسم قصير: غلاف Compose بلا أصناف موضعية من Tailwind؛ التوسيط بـ CSS (`inset:0; margin:auto`)؛ الحركة بـ `transform` وPointer Capture؛ لا `setState` أثناء الحركة؛ الهندسة في `compose-geometry.ts` |
| `docs/composewindow.md` | هذه الخطة |

الفحص الكامل: `npm run typecheck`، `npm run lint`، `npm test`، `npm run build`، و`cargo check --manifest-path src-tauri/Cargo.toml` (لا تغيير Rust، فقط للتأكد).

### 8.4 معايير القبول

- [ ] تحجيم من كل حافة وزاوية، والحافة المقابلة ثابتة، والحدود الدنيا 380×420 محترمة (وتصغر على الشاشات الضيقة).
- [ ] لا اهتزاز في شريط التنسيق أثناء التحجيم.
- [ ] تصغير نافذة التطبيق أثناء الكتابة يعيد Compose إلى الداخل ولا يخفي العنوان.
- [ ] الوضعان الفاتح والداكن سليمان.
- [ ] التوثيق محدّث، والفحوص خضراء.

**توقف وأبلِغ.**

---

## 9. المخاطر والحدود

| الخطر | الأثر | التخفيف |
|---|---|---|
| لم يُشغَّل التطبيق في التشخيص | السبب الدقيق لفشل `translate:none` مجهول | الحل يلغي الصراع من أصله؛ والأمر الاختياري في المرحلة 0 يؤكد التشخيص |
| `DialogPrimitive.Content` مباشرة (بدون `DialogContent`) | فقدان زر X والأنماط المشتركة | زر إغلاق صريح وصنف خاص؛ و`ui/dialog.tsx` لا يُعدَّل |
| كتابة مباشرة على الـ DOM مع React | تعارض الأنماط عند إعادة الرسم | القيم نفسها في `style` عند `moved`، والكتابة المباشرة بنفس الخصائص فقط |
| `will-change` مفرط | استهلاك ذاكرة | فقط أثناء الحركة (الصنف `compose-gesture`) |
| مقابض خارج الحدود مع `overflow: clip` | مقابض لا تُلتقط | وضعها داخل الحدود (`0`) عند الحاجة |
| الإغلاق السريع بـ Escape/النقر على التعتيم | ضياع مسودة غير محفوظة | **خارج هذه الخطة** (موجود سابقاً)؛ يمكن إضافة تأكيد لاحقاً |
| `100dvh` على WebView2 | قياس مختلف | يعمل في WebView2 الحديث؛ وإن لم يعمل فاستخدم `100vh` |
| تعارض مع خطط أخرى | — | هذه الخطة لا تلمس `inbox.tsx` ولا القائمة؛ المعدَّل `compose-dialog.tsx` و`styles.css` فقط |

---

## 10. معايير القبول النهائية

- تفتح Compose في **منتصف الشاشة** بالحجم الصحيح وعنوانها وحقولها ظاهرة، في كل حجم لنافذة التطبيق وفي كل مرة.
- السحب والتحجيم سلسان، ويتوقفان فوراً عند ترك الزر ولو خارج النافذة.
- لا تخرج النافذة من الشاشة ولا يختفي مقبض السحب أبداً.
- لا يُحفظ الموضع ولا الحجم بين المرات.
- نقر مزدوج على العنوان يعيدها إلى المنتصف.
- لا تغيير في وظائف الكتابة والإرسال والمسودات والمرفقات.
- التوثيق محدّث، والفحوص خضراء.
