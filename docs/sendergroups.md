# خطة تجميع الرسائل حسب المرسل — MailFlow

> **الحالة:** منفّذة بالكامل. المراحل 0–3 و6، والمرحلتان الاختياريتان 4 و5.
> **النطاق:** عرض رسائل القائمة في **مجموعات حسب المرسل**، كل مجموعة قابلة للطي والفتح. ملف مستقل عن خطتي عارض المرفقات والجرس.
> **الملف النهائي:** هذا الملف (`docs/sendergroups.md`).
> **التاريخ:** 2026-11-30
> **الأساس:** قراءة `inbox.tsx` و`preferences.tsx` و`domain.ts` و`styles.css` و`README.md`.
>
> **قرارا المرحلتين الاختياريتين:**
> - المرحلة 4: الخيار **ب** — قاعدة نطاق يدوية بلا أي اعتمادية جديدة (`tldts` لم يُضف).
> - المرحلة 5: الخيار **1** — سحب رأس المجموعة لإعادة ترتيب المجموعات، بـ HTML5 drag and drop الأصلي، والترتيب محفوظ في `localStorage` تحت `mailflow.group-order` لكل `account|folder`.

---

## 0. قواعد العمل للوكيل

1. نفّذ **مرحلة واحدة فقط** ثم اكتب تقريراً قصيراً (ما تغيّر، ما نجح من الفحوص) و**توقف** حتى يقول المستخدم «التالي».
2. اقرأ `AGENTS.md` و`README.md` §13 قبل التعديل. الأولوية لهما عند التعارض، وأبلِغ به.
3. **لا تغيّر أي شيء في Rust ولا قاعدة البيانات.** هذه الميزة عرض فقط، تعمل على الرسائل المخزّنة أصلاً في الواجهة.
4. الواجهة المعتمدة بصرياً لا تُعاد تصميمها (README §13 البند 2). الوضع الافتراضي (الميزة مطفأة) يجب أن يبقى مطابقاً للحالي حرفياً.
5. المنطق الخالص (التجميع) في ملف مستقل قابل للاختبار، لا داخل `inbox.tsx` (الملف بحجم 2187 سطراً؛ لا تضف إليه منطقاً كبيراً).
6. لا `invoke` من المكونات. لا تعدّل `src/routeTree.gen.ts`.
7. لا تشغّل التطبيق؛ التجربة اليدوية للمستخدم عبر `npm run tauri dev`.
8. المعلومة الناقصة: اسأل المستخدم، لا تخمّن.

---

## 1. الهدف

1. زر في شريط القائمة يشغّل **Group by sender**.
2. كل مرسل له رسالتان أو أكثر في القائمة الحالية يظهر كـ**مجموعة واحدة**: رأس يحمل اسم المرسل وعدد الرسائل وعدد غير المقروء وآخر موضوع ووقته، وتحته الرسائل عند الفتح.
3. المجموعة تُطوى وتُفتح بنقرة أو بالكيبورد، وتبدأ **مطوية**.
4. المرسل ذو الرسالة الواحدة يبقى صفاً عادياً (لا مجموعة من واحد).
5. إجراءات على المجموعة كلها: تعليم كمقروء، أرشفة، نقل إلى المحذوفات (مع الاحتفاظ بنفس تحذيرات الحذف الحالية).
6. لا يتغير أي شيء عندما تكون الميزة مطفأة.

### خارج النطاق (إلا إن وافق المستخدم)

- تجميع حسب الموقع/النطاق (المرحلة 4 اختيارية).
- سحب المجموعات وإعادة ترتيبها (المرحلة 5 اختيارية؛ **المعنى غير مؤكد**، انظر §6).
- حفظ حالة الفتح/الطي بين تشغيلات التطبيق.
- أي تغيير على Rust أو SQLite أو مزامنة البريد.
- تجميع Sent وDrafts (المرسل فيهما هو المستخدم نفسه).

---

## 2. الوضع الحالي — حقائق مؤكدة من الكود (2026-11-30)

| العنصر | السلوك الآن | المرجع |
|---|---|---|
| حقول المرسل | `Mail.sender` (الاسم المعروض) و`Mail.address` (العنوان). كلاهما موجود في كل رسالة | `domain.ts` ~192 |
| بناء القائمة | `matching` ← فرز `switch (sort)` ← `leadWith` لأنواع Inbox ← `visible` | `inbox.tsx` ~228–272 |
| الفرز | `newest`, `oldest`, `unread`, `starred`, `sender` (A–Z), `subject` | `inbox.tsx` ~95 |
| Priority Inbox | ثلاثة أقسام `prioritySections` (رسالة قد تظهر في قسمين) | `inbox.tsx` ~275 |
| رسم الصفوف | `renderRow(m)` واحدة تُستخدم في القائمة الرئيسية وأقسام Priority والقوائم الأخرى | `inbox.tsx` ~475 |
| فواصل التاريخ | تُحسب من `m.time` على `visible[index-1]` | `inbox.tsx` ~816 |
| التالي/السابق | يستخدمان `visible.findIndex` و`position`/`total` | `inbox.tsx` ~908–918 |
| التحديد | `checkedIds`, `selectionMode`, `toggleChecked`, تحديد الكل `visible.map(...)` | `inbox.tsx` ~450، ~652 |
| إجراءات جماعية | `applyAction(ids, action)` (يتضمن تحذير الحذف غير المؤرشف) و`deleteMessages(ids)` (يتضمن تأكيد الحذف النهائي في Trash) | `inbox.tsx` ~304، ~374 |
| أسماء الإجراءات | `"read"`, `"unread"`, `"archive"`, `"trash"`, ... | `domain.ts` ~52 |
| التفضيلات | في `localStorage` عبر `preferences.tsx` بمفاتيح `mailflow.*`، مثل `mailflow.inbox-type` | `preferences.tsx` ~14 |
| شريط القائمة | `.list-filters`: Inbox type (للـ Inbox فقط) ثم Sort | `inbox.tsx` ~741 |
| مكونات متاحة | `@radix-ui/react-collapsible` و`Checkbox` و`DropdownMenu` و`Avatar` و`IconButton` | `package.json`، `ui/` |
| مكتبة سحب وإفلات | **غير موجودة** في `package.json` | |
| اختبارات الواجهة | لا يوجد `src/test` ولا `setup.ts`، و`vitest.config.ts` يتطلبه | |
| CSS القائمة | `.email-list`, `.date-divider`, `.mail-section-title`, `.mail-section-count`, `.email-row` | `styles.css` ~962–1000 |

---

## 3. القرارات المعمارية

1. **المفتاح:** `senderKey(m)` = `m.address` بعد `trim` و`toLowerCase` وإزالة `<` `>`. إن كان العنوان فارغاً فاستخدم `m.sender` بحروف صغيرة. إن كان كلاهما فارغاً فالرسالة **لا تتجمع أبداً** (مفتاحها `m.id`).
   - مثال: `Trip.com <Trip.com@newsletter.trip.com>` → `trip.com@newsletter.trip.com`، و`Indeed <donotreply@match.indeed.com>` → `donotreply@match.indeed.com`.
2. **الحد الأدنى للمجموعة:** رسالتان (`MIN_GROUP_SIZE = 2`). الأقل يبقى صفاً عادياً.
3. **الترتيب:** ترتيب القائمة (حسب Sort وInbox type) يبقى كما هو. موضع المجموعة = موضع **أول** رسالة منها في القائمة؛ وأعضاؤها يحتفظون بترتيبهم الأصلي.
4. **الحالة الافتراضية للمجموعة:** مطوية. حالة الفتح في الذاكرة فقط (`Set<string>` داخل `InboxView`)، والمفتاح `scope|senderKey` حيث `scope = account|folder` (وللأقسام: `|عنوان القسم`)، فلا تتداخل المجموعات بين الحسابات والمجلدات والأقسام.
5. **تفضيل الميزة:** `groupBySender` في `preferences.tsx` (`mailflow.group-by-sender`)، الافتراضي **`false`** حفاظاً على الواجهة المعتمدة. (إن أراد المستخدم تشغيلها افتراضياً فالتغيير سطر واحد.)
6. **أين تعمل:** كل المجلدات والتسميات عدا `sent` و`drafts`.
7. **البحث:** عند وجود نص بحث **يُعطَّل التجميع** (نتائج مسطحة)، حتى لا تُخفي مجموعة مطوية نتيجة مطابقة.
8. **اختيار رسالة داخل مجموعة مطوية** (من البحث السابق، أو التالي/السابق، أو الجرس): تُفتح مجموعتها مرة واحدة عند تغيّر `selectedId` فقط، ويستطيع المستخدم طيها بعد ذلك (الرسالة المفتوحة تبقى في لوحة القراءة).
9. **التنقل:** التالي/السابق و`position`/`total` يعملان على **الرسائل الظاهرة فقط** (الصفوف المفردة + أعضاء المجموعات المفتوحة)، فلا يمرّ المستخدم على 20 رسالة مخفية. تحديد الكل وعدّاد التذييل `1–N of N` يبقيان على `visible` (كل الرسائل).
10. **Priority Inbox:** يُطبَّق التجميع داخل كل قسم على حدة، ومفتاح الفتح يتضمن عنوان القسم.
11. **المنطق الخالص** في `src/components/mail/sender-groups.ts` بلا React، والاختبارات بجانبه.

---

## 4. المرحلة 0 — خط الأساس (بلا تعديل ملفات)

```text
npm run typecheck
npm run lint
npm test
```

أبلِغ بالنتائج، وبوجود `src/test/setup.ts` (توقّع: غير موجود) وأي اختبارات واجهة. غياب الملفات لا يُصلَح هنا بل في المرحلة 1.

---

## 5. المرحلة 1 — المنطق الخالص + اختباراته (بلا واجهة)

**ملف جديد:** `src/components/mail/sender-groups.ts`، `sender-groups.test.ts`، و`src/test/setup.ts` إن لم يوجد (`import "@testing-library/jest-dom/vitest";`).

```ts
import type { Mail } from "@/types/domain";

export const MIN_GROUP_SIZE = 2;

/** A run of messages from one sender, shown under one collapsible header. */
export type SenderGroup = {
  kind: "group";
  /** Unique inside one list scope; used for the open/closed state. */
  key: string;
  /** Newest message first, in the list's own order. */
  messages: Mail[];
  unread: number;
};
export type ListEntry = { kind: "message"; message: Mail } | SenderGroup;

/** Who sent this: the address, lowercased; the name if there is no address. */
export function senderKey(message: Mail): string | null {
  const address = message.address.trim().replace(/^<|>$/g, "").toLowerCase();
  if (address) return address;
  const name = message.sender.trim().toLowerCase();
  return name || null;
}

/**
 * Turns a flat, already-sorted list into entries. A group sits where its first
 * message sat, so the person's sort order is kept; senders with fewer than
 * `minSize` messages stay plain rows.
 */
export function groupBySender(messages: Mail[], minSize = MIN_GROUP_SIZE): ListEntry[] {
  // 1. count per key  2. walk the list once, emit a group at its first member
  //    and skip the later members  3. keys that never reach minSize stay rows.
  throw new Error("implement");
}

/** Messages that are on screen: plain rows plus members of open groups. */
export function shownMessages(entries: ListEntry[], isOpen: (key: string) => boolean): Mail[];

/** Which group (if any) holds a message; used to open it when selected. */
export function groupKeyByMessageId(entries: ListEntry[]): Map<string, string>;

/** The message a date divider is computed from: a group's newest message. */
export function anchorOf(entry: ListEntry): Mail;
```

(الجسم يُكتب كاملاً؛ `throw` يحدّد الجزء المطلوب فقط. `groupBySender` يعيد المفتاح الخام؛ **المفتاح الكامل للحالة** `scope|key` يُبنى في الواجهة.)

### اختبارات (`sender-groups.test.ts`)

- `senderKey`: عنوان بحروف كبيرة وفراغات؛ عنوان فارغ → الاسم؛ كلاهما فارغ → `null`.
- 20 رسالة من `Trip.com@newsletter.trip.com` و5 من `donotreply@match.indeed.com` وثلاث مفردة → مجموعتان وثلاثة صفوف.
- موضع المجموعة = موضع أول عضو، وترتيب الأعضاء محفوظ.
- مرسل برسالة واحدة → صف عادي.
- مرسل بلا هوية → لا يتجمع حتى لو تكرر.
- `unread` يعدّ غير المقروء فقط.
- `shownMessages`: مجموعة مطوية تُخفي أعضاءها، ومفتوحة تُظهرهم.
- `groupKeyByMessageId` يعيد مفتاح كل عضو، ولا يحتوي الصفوف المفردة.
- قائمة فارغة → `[]`. ومرسل بأسماء مختلفة وعنوان واحد → مجموعة واحدة.

**ينتهي عندما:** `npm run typecheck` و`lint` و`test` تنجح. **توقف وأبلِغ.**

---

## 6. المرحلة 2 — الواجهة: التبديل والرأس والطي

**ملفات جديدة:** `src/components/mail/sender-group.tsx`.
**تعديل:** `preferences.tsx`، `inbox.tsx`، `styles.css`.

### 6.1 التفضيل (`preferences.tsx`)

أضف `groupBySender: boolean` و`setGroupBySender` بنفس نمط `confirmLinkOpen` (مفتاح `mailflow.group-by-sender`، `readBoolean` مع الافتراضي `false`).

### 6.2 مكوّن الرأس (`sender-group.tsx`)

الخصائص (مقترحة): `group: SenderGroup`, `open: boolean`, `onToggle`, `bodyId`, ويُمرَّر ما يلزم للـ Avatar. المحتوى:

- زر الطي (`<button aria-expanded={open} aria-controls={bodyId}>`) يغطي معظم الرأس: شيفرون يدور، `Avatar` من أحدث رسالة (`avatar` و`initials` و`tone`)، اسم المرسل (`messages[0].sender`)، شارة العدد، شارة غير المقروء (`3 unread`) عند وجودها، ثم موضوع أحدث رسالة ووقتها `messages[0].time`.
- **لا أزرار متداخلة** (HTML غير صالح): خانة التحديد (المرحلة 3) وقائمة الإجراءات (المرحلة 3) عنصران شقيقان للزر لا أبناء له.
- يدعم Enter وSpace (الزر الأصلي يكفي).
- لا تكرّر `renderRow`؛ الرأس مكوّن مستقل.

### 6.3 تعديل `inbox.tsx` (بأقل لمس)

1. اقرأ `groupBySender` من `usePreferences()`.
2. بعد حساب `visible` و`prioritySections` أضف:

```ts
const groupingOn =
  groupBySenderPref && !search && folderKey !== "sent" && folderKey !== "drafts";
const scope = `${account}|${folderKey}`;
const [openGroups, setOpenGroups] = useState<Set<string>>(() => new Set());
const isOpen = (key: string) => openGroups.has(key);
```
(ضع `useState` مع بقية الحالات في أعلى المكوّن، لا بعد شرط.)

3. `entries = groupingOn ? groupBySender(visible) : null`، وللأقسام نفسه داخل كل قسم (مفتاح القسم ضمن `scope`). استخدم `useMemo` إن لزم.
4. **الرسم:** دالة صغيرة `renderEntries(entries, scopeKey)` تعيد لكل `ListEntry`: صفاً عبر `renderRow(m)` أو `<SenderGroupHeader/>` ثم، عند الفتح، `<div className="sender-group-body" id=...>` يحوي `renderRow` لكل عضو. فواصل التاريخ تُحسب بنفس المنطق الحالي لكن على `anchorOf(entry)` والمدخل السابق. عندما `groupingOn` خطأ يبقى المسار الحالي **حرفياً** دون أي تغيير.
5. **فتح المجموعة عند اختيار رسالة بداخلها**، مرة واحدة لكل تغيّر في `selectedId`:

```ts
const lastOpenedFor = useRef<string | null>(null);
useEffect(() => {
  if (!selectedId || lastOpenedFor.current === selectedId) return;
  lastOpenedFor.current = selectedId;
  const key = groupKeyById.get(selectedId);
  if (key) setOpenGroups((prev) => (prev.has(key) ? prev : new Set(prev).add(key)));
}, [selectedId, groupKeyById]);
```
(يجب أن تستخدم `groupKeyById` المحسوب من المفاتيح الكاملة `scope|key`. عند `selectedId` فارغ صفّر المرجع.)

6. **التنقل:** عرّف `navigable` = الرسائل الظاهرة بترتيب العرض (`shownMessages` على الإدخالات، أو `visible` إن كان التجميع مطفأً)، واستخدمه في `previous` و`next` و`position` و`total` (~908–918). تحديد الكل و`visible.length` في التذييل لا يتغيران.
7. أضف في `.list-filters` (بعد Sort، ويظهر خارج وضع التحديد كما هو Sort) زر تبديل `Button variant="toolbar"` بأيقونة من `lucide-react` (مثل `Users` أو `Layers`)، `aria-pressed={groupBySenderPref}`، `title="Group by sender"`، ونص `Group` يُخفى على الشاشات الضيقة كما يفعل `.inbox-type-label`. الزر لا يظهر في `sent` و`drafts`.
8. عدّاد غير المقروء وعنوان القائمة لا يتغيران.

### 6.4 CSS

أضف `.sender-group`, `.sender-group-head` (على نمط `.email-row` من حيث الحشو والخلفية عند hover)، `.sender-group-toggle`, `.sender-group-chevron` (دوران 90° عند `[aria-expanded="true"]`)، `.sender-group-count`, `.sender-group-unread`, `.sender-group-body` (حد جانبي/إزاحة خفيفة لتمييز الأعضاء). استخدم متغيرات الألوان الموجودة، وأرقاماً عربية/لاتينية كما هي. أضف `prefers-reduced-motion` لإلغاء حركة الدوران.

### 6.5 معايير القبول

- [ ] `npm run typecheck` و`lint` و`test` و`build` تنجح.
- [ ] الميزة مطفأة → القائمة والفواصل والتنقل **كما كانت تماماً**.
- [ ] مشغّلة → مجموعة لـ Trip.com ومجموعة لـ Indeed، مطويتان، بالعدد وغير المقروء وآخر موضوع.
- [ ] المرسل بالرسالة الواحدة صف عادي. Sent وDrafts بلا تجميع وبلا زر.
- [ ] كتابة نص في البحث تُسطّح النتائج، ومسحه يعيد المجموعات.
- [ ] اختيار رسالة (بالتالي/السابق أو من بحث سابق) داخل مجموعة مطوية تفتح المجموعة، ثم يمكن طيّها.
- [ ] التالي/السابق لا يمرّان على رسائل مجموعة مطوية.
- [ ] تحديد الكل والتذييل `1–N of N` ما زالا يشملان كل الرسائل.
- [ ] تبديل Priority Inbox يجمّع داخل كل قسم.
- [ ] الكيبورد: Tab إلى الرأس، Enter/Space يطوي ويفتح، و`aria-expanded` صحيح.
- [ ] يدوي: عند 900px وأقل، وفي وضع single pane، لا يكسر الرأس التخطيط.

**توقف وأبلِغ.**

---

## 7. المرحلة 3 — التحديد وإجراءات المجموعة

**تعديل:** `sender-group.tsx`، `inbox.tsx`، `styles.css`.

1. **خانة تحديد الرأس** (في وضع التحديد `selectionMode` فقط، وهي `input type="checkbox"` بنفس صنف `email-row-check mail-check`): تحدد/تلغي **كل أعضاء المجموعة** عبر `setCheckedIds`. حالتها: محددة إن كان كل الأعضاء محددين، **`indeterminate`** (عبر `ref` يضبط الخاصية) إن كان بعضهم، وإلا فارغة. النقر عليها لا يطوي المجموعة.
2. **قائمة إجراءات الرأس** (`DropdownMenu` بزر `⋯` شقيق للرأس، `aria-label="Actions for <sender>"`):
   - `Mark all as read` → `applyAction(ids, "read")` (يظهر إن وُجد غير مقروء).
   - `Archive all` → `applyAction(ids, "archive")`.
   - `Move all to Trash` → `deleteMessages(ids)` (ففي Trash يمرّ عبر تأكيد الحذف النهائي، وخارجها عبر تحذير «غير مؤرشف» الحالي). **لا تتجاوز هذه الدوال أبداً.**
   - `ids` = كل أعضاء المجموعة (وليس الظاهر فقط).
   - في Trash: اخفِ `Archive all` إن كان غير منطقي كما يفعل شريط الأدوات الحالي؛ اتبع سلوك الشريط.
3. بعد أي إجراء جماعي، إن كانت الرسالة المفتوحة ضمن المجموعة فاتبع السلوك الحالي في `applyAction` (إغلاق اللوحة عند الأرشفة/الحذف).
4. لا خيار «Mark as spam» ولا «Block sender» هنا (خارج النطاق).

### معايير القبول

- [ ] خانة الرأس تحدّد الكل وتُظهر الحالة الجزئية، والنقر عليها لا يطوي.
- [ ] `Mark all as read` ينزل بشارة غير المقروء إلى صفر ويحدّث العدّادات.
- [ ] `Move all to Trash` على مجموعة فيها رسائل غير مؤرشفة يُظهر التحذير الحالي (عند وجود أرشيف مفعّل)، وفي Trash يطلب التأكيد النهائي.
- [ ] الإجراء يعمل على **كل** الأعضاء حتى لو كانت المجموعة مطوية.
- [ ] `npm run typecheck`/`lint`/`test`/`build` تنجح.

**توقف وأبلِغ.**

---

## 8. المرحلة 4 — (اختيارية) التجميع حسب الموقع/النطاق — تتطلب قرار المستخدم

> **لا تبدأها دون موافقة صريحة.**

المشكلة: Indeed قد يرسل من `donotreply@match.indeed.com` ومن `alert@indeed.com`، فيظهر كمجموعتين. الحل «حسب النطاق» يحتاج استخراج النطاق الأساسي (registrable domain) بشكل صحيح، وهذا يتطلب قائمة اللاحقات العامة (مثل `.co.uk`)، وإلا أخطأ الاستنتاج البسيط.

الخيارات (اسأل المستخدم):

- **أ)** إضافة حزمة `tldts` (حزمة صغيرة) واستخدامها في `senderKey` عندما يكون الوضع «By site».
- **ب)** قاعدة يدوية بسيطة (آخر تسميتين من النطاق، وثلاث إن كانت الأخيرة رمز دولة والتي قبلها ≤ 3 أحرف) بدقة تقريبية وبلا اعتماديات.
- **ج)** البقاء على العنوان فقط.

إن وافق: وضع ثانٍ `groupMode: "address" | "site"` في التفضيلات (`mailflow.group-mode`) وعنصر في قائمة صغيرة بجانب زر Group (أو داخل Sort)، والدالة `senderKey(m, mode)` مع اختبارات: `newsletter.trip.com` و`trip.com` → `trip.com`، و`a.b.co.uk` → `b.co.uk`، وعنوان بلا `@` لا يكسر الدالة.

---

## 9. المرحلة 5 — (اختيارية) السحب — تتطلب توضيحاً من المستخدم

> **لا تبدأها دون توضيح.** عبارة «قابلة للسحب» تحتمل أكثر من معنى، ولا توجد حالياً مكتبة سحب وإفلات في المشروع.

اسأل المستخدم أيّ معنى يقصد:

1. **سحب لإعادة ترتيب المجموعات** (مثلاً وضع Indeed فوق Trip.com دائماً): يتطلب ترتيباً مخصصاً محفوظاً (`localStorage` غالباً) وإما مكتبة مثل `@dnd-kit/sortable` أو HTML5 drag and drop الأصلي، وقد يتعارض مع الفرز المختار (Sort).
2. **سحب رسالة إلى مجموعة/تسمية:** غير مرتبط بالتجميع حسب المرسل (تسميات Labels موجودة أصلاً).
3. **طي وفتح فقط** (وهو ما تنفذه المراحل 2–3 بالفعل).

لا تضف اعتمادية جديدة دون موافقة.

---

## 10. المرحلة 6 — التوثيق والفحص النهائي

| الملف | ما يُضاف |
|---|---|
| `README.md` §4.2 | **Group by sender** في شريط القائمة: المفتاح، الحد الأدنى، الطي، تعطيله مع البحث وفي Sent/Drafts، الأثر على التالي/السابق |
| `README.md` §4.7 | خانة تحديد المجموعة وإجراءاتها |
| `README.md` §2 | ملف `sender-groups.ts` و`sender-group.tsx` في شجرة المصدر |
| `README.md` §11 | الحدود: الحالة لا تُحفظ بين التشغيلات، مفتاح العنوان لا النطاق (إلا إن نُفّذت المرحلة 4)، التجميع لما هو محمّل في الواجهة فقط (Load more) |
| `README.md` §14 | مدخل تغيير بالتاريخ |
| `AGENTS.md` | قسم قصير: المنطق الخالص في `sender-groups.ts`، الميزة عرض فقط، لا لمس لـ Rust، لا أزرار متداخلة في الرأس، الإجراءات الجماعية عبر `applyAction`/`deleteMessages` فقط |
| `docs/sendergroups.md` | هذه الخطة |

الفحص الكامل: `npm run typecheck`، `npm run lint`، `npm test`، `npm run build`. (لا تغيير في Rust، لكن شغّل `cargo check --manifest-path src-tauri/Cargo.toml` للتأكد أنه سليم.)

---

## 11. المخاطر والحدود

| الخطر | الأثر | التخفيف |
|---|---|---|
| ملف `inbox.tsx` ضخم (2187 سطراً) | تعارض وصعوبة قراءة | المنطق في `sender-groups.ts`، والرسم في `sender-group.tsx`، وفي `inbox.tsx` ربط فقط |
| `visible` يستخدم في أماكن عدة | أخطاء تنقل/تحديد | القرار §3.9: التنقل على `navigable`، وتحديد الكل والتذييل على `visible` |
| رسالة محددة داخل مجموعة مطوية | لوحة قراءة بلا صف ظاهر | الفتح مرة واحدة عند تغيّر `selectedId` |
| مرسلون بعناوين كثيرة لنفس الموقع | مجموعات متعددة للموقع نفسه | المرحلة 4 الاختيارية |
| 20 رسالة من مرسل لكن «Load more» لم يحمّل البقية | العدد في الرأس أقل من الحقيقي | موثّق؛ العدد = المحمّل في الواجهة |
| زر داخل زر في الرأس | HTML غير صالح ومشاكل كيبورد | عناصر شقيقة، لا متداخلة |
| إجراء جماعي على رسائل مخفية | حذف بلا قصد | الأسماء واضحة (`Move all to Trash`)، ويمر عبر `deleteMessages` بتحذيراته |
| أداء | بطء مع آلاف الرسائل | تجميع O(n) بلا حلقات متداخلة، و`useMemo` للإدخالات |
| الاختبارات: لا يوجد `src/test/setup.ts` | فشل `npm test` | تُنشأ في المرحلة 1 إن لم تُنشأ في خطة سابقة |
| تعارض مع خطة الجرس | الاثنتان تعدّلان `inbox.tsx` | الجرس ينقل `selectedId` إلى السياق (باسم مستعار لا يغيّر الكود)، وهذه الخطة لا تعتمد عليه؛ نفّذ إحداهما كاملة قبل الأخرى |

---

## 12. معايير القبول النهائية

- زر Group by sender يعمل، ومطفأ افتراضياً، وحين يُطفأ تعود القائمة كما كانت تماماً.
- Trip.com وIndeed (وأي مرسل متكرر) يظهرون كمجموعات مطوية بالعدد وغير المقروء وآخر موضوع.
- الطي والفتح بالفأرة والكيبورد، والتالي/السابق وتحديد الكل والبحث تتصرف كما في §3.
- إجراءات المجموعة (قراءة، أرشفة، حذف) تعمل على كل الأعضاء وتحترم تحذيرات الحذف الحالية.
- لا تغيير في Rust ولا قاعدة البيانات.
- التوثيق محدّث، والفحوص خضراء.
