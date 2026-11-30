# خطة أزرار الإجراءات عند الهوفر على الرسالة — MailFlow

> **الحالة:** منفّذة بالكامل (2026-11-30). تبقى مرجعاً للقرارات، وليست خطة قيد التنفيذ.
> **النطاق:** شريط أزرار يظهر عند تمرير الفأرة على أي رسالة في القائمة (مثل Gmail): أرشفة، حذف، مقروء/غير مقروء، مهم، نجمة، نسخ احتياطي محلي. بدون Snooze. ملف مستقل عن بقية الخطط.
> **الملف النهائي:** `docs/rowactions.md` (هذا الملف).
> **التاريخ:** 2026-11-30
> **الأساس:** قراءة `inbox.tsx` و`styles.css` و`mail-primitives.tsx` و`use-archive.ts` و`README.md`.

---

## 0. قواعد العمل للوكيل

1. نفّذ **مرحلة واحدة فقط** ثم اكتب تقريراً قصيراً (ما تغيّر، ما نجح) و**توقف** حتى يقول المستخدم «التالي».
2. اقرأ `AGENTS.md` و`README.md` §13 قبل التعديل؛ الأولوية لهما عند التعارض.
3. **لا تغيّر Rust ولا قاعدة البيانات ولا الخدمات.** كل الإجراءات المطلوبة موجودة أصلاً (`applyAction`، `deleteMessages`، `archive.backupMessages`).
4. الواجهة المعتمدة بصرياً لا تُعاد تصميمها: عند عدم وجود هوفر يجب أن يبقى الصف **مطابقاً للحالي**.
5. المنطق الخالص (أي الأزرار تظهر ومتى) في ملف مستقل قابل للاختبار، لا داخل `inbox.tsx` (2187 سطراً).
6. **ممنوع استخدام حالة React للهوفر** (`onMouseEnter` + `useState`): كل حركة فأرة ستعيد رسم `InboxView` كله. الإظهار والإخفاء بـ **CSS فقط**.
7. لا `invoke` من المكونات. لا تعدّل `src/routeTree.gen.ts`. لا تشغّل التطبيق؛ التجربة اليدوية للمستخدم.
8. المعلومة الناقصة: اسأل المستخدم.

---

## 1. الهدف

1. تمرير الفأرة (أو تركيز الكيبورد) على أي رسالة يُظهر شريطاً صغيراً بأزرار: **أرشفة، حذف، مقروء/غير مقروء، مهم، نجمة، نسخ احتياطي**.
2. النقر على زر ينفّذ الإجراء على **هذه الرسالة فقط** دون فتحها ودون تحديدها.
3. نفس الشريط في كل أماكن القائمة: القائمة الرئيسية، أقسام Priority Inbox، والصفوف داخل مجموعات المرسل (إن نُفّذت خطة التجميع).
4. نفس قواعد الأمان الحالية للحذف (تحذير «غير مؤرشف»، وتأكيد الحذف النهائي في Trash).
5. لا تغيير لسلوك القائمة بدون هوفر.

### خارج النطاق

- Snooze (حسب طلبك).
- السحب على الشاشات اللمسية (Swipe) وأي وضع بلا فأرة؛ يبقى كما هو.
- تراجع (Undo) بعد الأرشفة/الحذف.
- أزرار على صفوف **Local archive** (صفحة الأرشيف المحلي `routes/archive.tsx`) لأن معناها مختلف.
- أي زر آخر (تسمية Label، نسخ، طباعة...).

---

## 2. الوضع الحالي — حقائق مؤكدة من الكود (2026-11-30)

| العنصر | السلوك الآن | المرجع |
|---|---|---|
| الصف | `renderRow(m)`: `<article role="button" tabIndex=0>` تُستخدم في القائمة وأقسام Priority والقوائم الأخرى | `inbox.tsx` ~475 |
| أزرار موجودة في الصف | نجمة وشعلة (مهم) في أسفل يمين الصف داخل `.email-row-end` مع `stopPropagation()` (أزرار داخل `article` بالفعل) | `inbox.tsx` ~534 |
| الإجراءات | `applyAction(ids, action)` و`deleteMessages(ids)` و`toggleStar(m)` و`toggleImportant(m)` | `inbox.tsx` ~304، ~374، ~442 |
| النسخ الاحتياطي | `archive.backupMessages.mutate(ids)`؛ التعطيل: `archiveRunning \|\| !archiveAvailable`، ورسالة مؤرشفة: `archivedAtById.has(id)` | `inbox.tsx` ~154–159، ~899 |
| أيقونات مستخدمة في التطبيق | `Archive` `Trash2` `Mail` `MailOpen` `Flame` `Star` `DatabaseBackup` (مستوردة مسبقاً في `inbox.tsx`) | `inbox.tsx` ~5–40 |
| عناوين الأزرار في لوحة القراءة | «Archive email»، «Delete email»/«Delete permanently»، «Mark as read/unread»، «Back up this message» | `inbox.tsx` ~1358–1399 |
| `IconButton` | `Button variant="toolbar"` مع `aria-label` و`title` | `mail-primitives.tsx` ~6 |
| الهوفر الحالي للصف | تغيير الخلفية فقط (`--sidebar`) | `styles.css` ~1013 |
| ازدحام الصف | الوقت أعلى اليمين، والنجمة/الشعلة/المشبك أسفل اليمين | `styles.css` ~1081، ~1143 |
| `folder` للرسالة | `inbox`, `sent`, `drafts`, `archive`, `spam`, `trash` | `domain.ts` |
| وضع التحديد | `selectionMode` + `checkedIds` + شريط أدوات جماعي | `inbox.tsx` ~675 |

### ⚠️ خلل موجود يجب إصلاحه كشرط مسبق

`applyAction` تستدعي `setSelectedId(null)` عند `archive` أو `trash` **لأي** رسالة (~319)، حتى لو لم تكن هي المفتوحة. كذلك `trashAnyway` (~324). حالياً لا يظهر الخلل لأن الإجراءات تُنفَّذ إما على الرسالة المفتوحة أو على التحديد. مع أزرار الهوفر: حذف رسالة ب أثناء قراءة رسالة أ **سيغلق أ**. الإصلاح في المرحلة 2 (§6.1).

---

## 3. القرارات المعمارية

1. **المكان:** شريط مطلق الموضع `position:absolute; top:8px; right:14px` داخل `article.email-row`، يغطي الوقت وجزءاً من سطر المرسل (كما يفعل Gmail). خلفيته `background: inherit` فتتبع لون الصف (عادي/hover/محدد) تلقائياً.
2. **الإظهار:** CSS فقط، `display:none` افتراضياً (فلا يدخل في ترتيب Tab عندما يكون مخفياً)، و`display:flex` عند `.email-row:hover` أو `.email-row:focus-within` (لكي يصل الكيبورد إليه: التركيز على الصف نفسه يُظهره، والـ Tab التالي يدخل أزراره). ضمن `@media (hover: hover) and (pointer: fine)` فقط.
3. **تكرار النجمة والشعلة:** هما موجودتان أصلاً أسفل الصف. أثناء إظهار الشريط (هوفر/تركيز) تُخفيان بـ `visibility:hidden` (يبقى مكانهما فلا يتحرك التخطيط)، لأن الشريط يحمل نفس الزرين مع حالتهما. بدون هوفر يبقيان كما هما.
4. **وضع التحديد:** لا يُرسم الشريط أبداً عندما `selectionMode` مفعّل (الشريط الجماعي هو المتحكم، وتجنباً للالتباس بين «هذه الرسالة» و«المحدد»).
5. **المنطق الخالص:** `src/components/mail/row-actions.ts` يحدد الأزرار وتسمياتها وحالتها حسب `message.folder`؛ و`row-actions.tsx` مكوّن عرض فقط يرسم الأيقونات ويستدعي `onRun(id)`.
6. **التنفيذ:** `inbox.tsx` يوفّر دالة واحدة `runRowAction(message, id)` تستدعي الدوال الحالية (لا منطق جديد للحذف).
7. **الترتيب:** Archive، Delete، Read/Unread، Important، Star، ثم فاصل، ثم Back up. (الحذف ليس في الطرف حتى لا يُنقر بالخطأ؛ الترتيب سهل التغيير في `row-actions.ts`.)
8. **قاعدة الاعتماد على `m.folder`** (مجلد الرسالة الفعلي) لا على المجلد المعروض.

### مصفوفة الأزرار

| مجلد الرسالة | الأزرار |
|---|---|
| `inbox` | Archive، Delete، Read/Unread، Important، Star، Back up |
| `archive` | Delete، Read/Unread، Important، Star، Back up (بلا Archive) |
| `spam` | Delete، Read/Unread، Back up |
| `sent` | Delete، Star، Back up |
| `drafts` | Delete |
| `trash` | Delete permanently، Back up |

- التسميات: `Archive`، `Delete` (وفي Trash `Delete permanently`)، `Mark as read` / `Mark as unread` (حسب `unread`)، `Mark as important` / `Remove importance`، `Star` / `Unstar`، `Back up message` / `Backed up <time>` / `A backup is already running` / `Set up the archive first` (عند التعطيل، بنفس منطق الشريط الجماعي ولوحة القراءة).
- الزرّان Important وStar يحملان `aria-pressed` وصنف `starred`/`important` الموجودين (ألوانهما من `--favorite`).

---

## 4. المرحلة 0 — خط الأساس (بلا تعديل ملفات)

```text
npm run typecheck
npm run lint
npm test
```

أبلِغ بالنتائج، وبوجود `src/test/setup.ts` (توقّع: غير موجود) وأي اختبارات واجهة. غياب الملفات يُصلَح في المرحلة 1.

---

## 5. المرحلة 1 — المنطق الخالص + اختباراته

**ملفات جديدة:** `src/components/mail/row-actions.ts`، `row-actions.test.ts`، و`src/test/setup.ts` إن لم يوجد (`import "@testing-library/jest-dom/vitest";`).

```ts
import type { Mail } from "@/types/domain";

export type RowActionId =
  | "archive" | "delete" | "toggleRead" | "toggleImportant" | "toggleStar" | "backup";

export type RowActionSpec = {
  id: RowActionId;
  label: string;
  /** For the two toggles that show a state (aria-pressed). */
  pressed?: boolean;
  disabled?: boolean;
};

export type RowActionContext = {
  archiveAvailable: boolean;   // the local archive is configured
  archiveRunning: boolean;     // a backup job is running
  archivedAt?: string;         // when this message was backed up, if it was
  formatTime: (value: string) => string; // formatReportTime from attachment-utils
};

/** Which hover buttons a message gets. Decided by the message's own folder. */
export function rowActionsFor(message: Mail, ctx: RowActionContext): RowActionSpec[] {
  // build from the matrix in section 3 of the plan
  throw new Error("implement");
}
```

(يُكتب الجسم كاملاً؛ `throw` يحدّد الجزء المطلوب فقط.)

### اختبارات (`row-actions.test.ts`)

- لكل مجلد (`inbox`, `archive`, `spam`, `sent`, `drafts`, `trash`): الأزرار المتوقعة بالترتيب (جدول §3).
- `unread: true` → `Mark as read`؛ `unread: false` → `Mark as unread`.
- `starred`/`important` يغيّران التسمية و`pressed`.
- في Trash التسمية `Delete permanently`.
- النسخ الاحتياطي: معطّل ومسمّاه «A backup is already running» عند `archiveRunning`؛ معطّل «Set up the archive first» عند `!archiveAvailable`؛ معطّل «Backed up <time>» عند `archivedAt`؛ ومفعّل عدا ذلك.
- رسالة بمجلد غير معروف → مصفوفة فارغة (لا يُرسم شريط).

**ينتهي عندما:** `npm run typecheck` و`lint` و`test` تنجح. **توقف وأبلِغ.**

---

## 6. المرحلة 2 — الواجهة والتكامل

**ملف جديد:** `src/components/mail/row-actions.tsx`.
**تعديل:** `inbox.tsx`، `styles.css`.

### 6.1 إصلاح الشرط المسبق (`inbox.tsx`)

اجعل مسح الاختيار مقصوراً على الرسائل المعنية:

```ts
// applyAction
messageAction.mutate({ messageIds: ids, action });
if (action === "trash" || action === "archive") {
  setSelectedId((current) => (current && ids.includes(current) ? null : current));
}

// trashAnyway(ids)
setSelectedId((current) => (current && ids.includes(current) ? null : current));
```
السلوك القديم (حذف/أرشفة الرسالة المفتوحة أو المحددة) يبقى كما كان؛ والتغيير الوحيد أن رسالة أخرى لا تُغلق. تحقق أن `trashAnyway` ما زالت تمسح `checkedIds` و`selectionMode` كما كانت.

### 6.2 المكوّن `row-actions.tsx`

```tsx
// props: { actions: RowActionSpec[]; ownerLabel: string; onRun: (id: RowActionId) => void }
```
- يرسم `<div className="row-actions" role="toolbar" aria-label={`Actions for ${ownerLabel}`}>` ثم `IconButton` لكل زر (التسمية من `spec.label`، `disabled` و`aria-pressed` من الـ spec).
- الأيقونات: `archive→Archive`، `delete→Trash2`، `toggleRead→` (`MailOpen` عندما التسمية «Mark as read» و`Mail` عندما «Mark as unread»)، `toggleImportant→Flame`، `toggleStar→Star`، `backup→DatabaseBackup`. يمكن إضافة حقل `icon` إلى الـ spec بدل الاستدلال من التسمية إن كان أنظف (ضع هذا القرار في `row-actions.ts`).
- فاصل رأسي (`tool-divider` أو عنصر مماثل) قبل `backup`.
- على الحاوية: `onClick={(e) => e.stopPropagation()}` و`onKeyDown={(e) => e.stopPropagation()}` (لا فتح للرسالة ولا تفعيل لمعالج Enter/Space الخاص بالصف).
- على كل زر: `onClick={(e) => { e.stopPropagation(); onRun(spec.id); }}`.
- صنف الحالة لزري Star وImportant: `starred` و`important` (موجودان في CSS).

### 6.3 التكامل في `inbox.tsx`

داخل `renderRow(m)` (فيعمل في القائمة وأقسام Priority والمجموعات تلقائياً)، بعد `.email-row-content` وقبل إغلاق `</article>`:

```tsx
{!selectionMode && (
  <RowActions
    actions={rowActionsFor(m, {
      archiveAvailable,
      archiveRunning,
      archivedAt: archivedAtById.get(m.id),
      formatTime: formatReportTime,
    })}
    ownerLabel={`${m.sender}: ${m.subject}`}
    onRun={(id) => runRowAction(m, id)}
  />
)}
```
وأضف دالة بجانب `toggleStar`:

```ts
function runRowAction(m: MailMessage, id: RowActionId) {
  switch (id) {
    case "archive":         applyAction([m.id], "archive"); break;
    case "delete":          deleteMessages([m.id]); break;               // keeps both safety dialogs
    case "toggleRead":      applyAction([m.id], m.unread ? "read" : "unread"); break;
    case "toggleImportant": toggleImportant(m); break;
    case "toggleStar":      toggleStar(m); break;
    case "backup":          archive.backupMessages.mutate([m.id]); break;
  }
}
```
(لا تستدعِ `messageAction.mutate` مباشرة؛ مرّ دائماً عبر `applyAction`/`deleteMessages` ليبقى تحذير «غير مؤرشف» وتأكيد الحذف النهائي في Trash.)

أضف صنفاً على الصف عند وجود الشريط (مثلاً `has-row-actions`) إن احتجته لقاعدة CSS الإخفاء.

### 6.4 CSS (`styles.css`)

```css
.row-actions {
  display: none;
  position: absolute;
  top: 8px;
  right: 14px;
  z-index: 2;
  align-items: center;
  gap: 2px;
  padding: 2px 4px;
  background: inherit;            /* follows normal / hover / selected row colour */
  border: 1px solid var(--border);
  border-radius: 6px;
  box-shadow: 0 1px 3px rgb(0 0 0 / 8%);
}
.row-actions .icon-button { width: 24px; height: 24px; }
.row-actions svg { width: 14px; height: 14px; }
.row-actions .starred,
.row-actions .important { color: var(--favorite); }
.row-actions .important svg { fill: currentColor; }
.row-actions .starred svg { fill: currentColor; }   /* match how the bottom star looks when set */

@media (hover: hover) and (pointer: fine) {
  .email-row:hover .row-actions,
  .email-row:focus-within .row-actions { display: flex; }
  /* The bottom star/flame would duplicate the toolbar: hide them (keeping
     their space) while it is up. */
  .email-row:hover .email-row-end .icon-button,
  .email-row:focus-within .email-row-end .icon-button { visibility: hidden; }
}
```
- افحص `.starred svg` الحالي في الملف قبل إضافة قاعدة `fill` حتى لا تتناقض مع النجمة السفلية.
- تأكد أن الحاوية `.email-row` تبقى `position: relative` (موجودة).
- لا تستخدم قياسات تعتمد على `--mail-scale` للأزرار (حجم ثابت).
- في وضع الشاشة الضيقة/اللمس لا شيء يظهر (الاستعلام لا يطابق).

### 6.5 معايير القبول

- [ ] `npm run typecheck` و`lint` و`test` و`build` تنجح.
- [ ] بدون هوفر: الصف مطابق للحالي تماماً (بما فيه النجمة والشعلة السفليتان).
- [ ] هوفر على رسالة في Inbox يُظهر 6 أزرار، وبها فاصل قبل Back up، ويختفي الوقت تحتها دون قفزة في التخطيط.
- [ ] Archive يأخذ الرسالة من القائمة؛ Delete يرسلها إلى Trash (وإن كان الأرشيف المحلي مفعّلاً ورسالة غير مؤرشفة ظهر التحذير الحالي)؛ Mark as read/unread يبدّل حالتها؛ Important وStar يبدّلان ويلوّنان؛ Back up يعمل أو يكون معطلاً بالسبب الصحيح.
- [ ] النقر على زر **لا يفتح الرسالة ولا يغيّر الاختيار**.
- [ ] حذف رسالة ب أثناء قراءة رسالة أ **لا يغلق أ** (الإصلاح 6.1)؛ وحذف أ نفسها يغلقها كما كان.
- [ ] في Trash: «Delete permanently» تفتح تأكيد الحذف النهائي الحالي.
- [ ] لا يظهر الشريط في وضع التحديد (`selectionMode`).
- [ ] Priority Inbox وصفوف المجموعات (إن وُجدت) تُظهره.
- [ ] الكيبورد: Tab إلى الصف يُظهر الشريط، وTab التالي يدخل أزراره، وEnter/Space على زر ينفّذه فقط دون فتح الرسالة.
- [ ] لا إعادة رسم لـ `InboxView` عند تحريك الفأرة (لا حالة هوفر).

**توقف وأبلِغ.**

---

## 7. المرحلة 3 — الصقل والتوثيق

1. **ضيق الصف:** عند عرض ≤ 1250px (إعدادات `.email-row` هناك أطول) تأكد أن الشريط لا يخرج من الصف ولا يغطي الاسم كله؛ إن لزم صغّر الفجوة.
2. **الوضع الداكن:** تحقق أن الشريط مقروء (متغيرات الألوان فقط).
3. **خلفية Selected:** تأكد أن `background: inherit` يعطي لون `--selection` على الصف المفتوح (وإلا استخدم متغيراً صريحاً حسب الحالة).
4. **التركيز بعد الإجراء:** عند اختفاء الصف (أرشفة/حذف) قد يفقد التركيز؛ لا حل مطلوب الآن، لكن سجّل ما تلاحظه في التقرير.
5. **التوثيق:**

| الملف | ما يُضاف |
|---|---|
| `README.md` §4.2 | أزرار الهوفر على صف الرسالة: القائمة، مصفوفة الأزرار حسب المجلد، تفعيلها للفأرة فقط |
| `README.md` §4.7 | الفرق بين أزرار الهوفر (رسالة واحدة) وشريط التحديد الجماعي، وأن الشريط يختفي في وضع التحديد |
| `README.md` §2 | ملفا `row-actions.ts` و`row-actions.tsx` في شجرة المصدر |
| `README.md` §11 | الحدود: لا أزرار على اللمس، لا تراجع، لا أزرار في Local archive |
| `README.md` §14 | مدخل تغيير بالتاريخ، وذكر إصلاح مسح الاختيار |
| `AGENTS.md` | قسم قصير: الإظهار بـ CSS فقط (لا حالة هوفر)، الإجراءات عبر `applyAction`/`deleteMessages` فقط، المصفوفة في `row-actions.ts` |
| `docs/rowactions.md` | هذه الخطة |

6. الفحص الكامل: `npm run typecheck`، `npm run lint`، `npm test`، `npm run build`، و`cargo check --manifest-path src-tauri/Cargo.toml` (لا تغيير Rust، فقط للتأكد).

---

## 8. المخاطر والحدود

| الخطر | الأثر | التخفيف |
|---|---|---|
| إغلاق الرسالة المفتوحة عند إجراء على صف آخر | تجربة سيئة | إصلاح `applyAction` و`trashAnyway` (§6.1) |
| حذف بنقرة واحدة | حذف خاطئ | يذهب إلى Trash (قابل للاسترجاع)، والتحذير الحالي «غير مؤرشف» يبقى، والحذف النهائي يطلب تأكيداً؛ ولا Undo في هذه الخطة |
| حالة هوفر في React | بطء شديد | محظورة؛ CSS فقط |
| أزرار مخفية قابلة للتركيز | كيبورد مربك | `display:none` عند عدم الهوفر/التركيز |
| تغطية الشريط للاسم/الوقت | معلومة مخفية مؤقتاً | نفس سلوك Gmail؛ يختفي بمجرد ابتعاد الفأرة |
| ازدواج النجمة والشعلة | زرّان بالوظيفة نفسها | إخفاء السفليتين أثناء الهوفر فقط |
| أزرار داخل `article role=button` | قارئات الشاشة | موجود أصلاً بالنجمة والشعلة؛ والشريط `role="toolbar"` مسمّى |
| صفوف المجموعات (خطة التجميع) | تعارض | تستخدم `renderRow` نفسها فتحصل على الشريط دون عمل إضافي |
| تعارض مع خطة التجميع في `inbox.tsx` | دمج صعب | تعدّلان مواضع مختلفة؛ نفّذ إحداهما كاملة قبل الأخرى |
| الاختبارات: لا يوجد `src/test/setup.ts` | فشل `npm test` | يُنشأ في المرحلة 1 إن لم يُنشأ سابقاً |

---

## 9. معايير القبول النهائية

- هوفر (أو تركيز كيبورد) على أي رسالة يعرض شريطاً بأزرار الأرشفة والحذف والمقروء والمهم والنجمة والنسخ الاحتياطي، حسب مجلد الرسالة.
- كل زر ينفّذ على هذه الرسالة فقط دون فتحها، بنفس مسارات الأمان الحالية.
- بدون هوفر لا يتغير أي شيء في الواجهة.
- لا يغلق إجراء على رسالة رسالةً أخرى مفتوحة.
- لا تغيير في Rust ولا قاعدة البيانات ولا الخدمات.
- التوثيق محدّث، والفحوص خضراء.
