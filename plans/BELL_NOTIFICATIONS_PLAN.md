# خطة جرس التنبيهات وإشعارات ويندوز — MailFlow

> **الحالة:** خطة للتنفيذ، لم يُعدَّل أي كود بعد.
> **النطاق:** الجرس المفيد، الإعدادات الحقيقية، إشعارات ويندوز. (لا علاقة لها بخطة عارض المرفقات؛ ملف مستقل.)
> **الملف النهائي:** يُنسخ إلى `docs/bellplan.md` (وهي النسخة المصحّحة من `docs/bill.md`؛ إن شئت استبدلها).
> **التاريخ:** 2026-11-29
> **الأساس:** `docs/bill.md` بعد مطابقته على الكود الحالي. التصحيحات في §3.

---

## 0. قواعد العمل للوكيل

1. نفّذ **مرحلة واحدة فقط** ثم اكتب تقريراً قصيراً (ما تغيّر، ما نجح من الفحوص) و**توقف** حتى يقول المستخدم «التالي».
2. اقرأ `AGENTS.md` و`README.md` §13 قبل أي تعديل. إن تعارضت قاعدة فيهما مع هذه الخطة فالأولوية لهما، وأبلِغ بالتعارض.
3. لا `unwrap()`/`expect()` خارج الاختبارات. الأخطاء عبر `AppError`.
4. لا تعدّل `src/routeTree.gen.ts`. لا تعيد تصميم أي واجهة؛ فقط ما يلزم.
5. DTO في Rust و`src/types/domain.ts` يتغيران معاً. لا `invoke` من المكونات؛ الخدمات فقط (`src/services`).
6. لا تشغّل التطبيق. التجربة اليدوية للمستخدم عبر `npm run tauri dev`.
7. `cargo check --manifest-path src-tauri/Cargo.toml` (قيمة `jobs = 4` مضبوطة مسبقاً؛ لا تمرّر `-j`).
8. فشل الإشعار **لا يفشل المزامنة** أبداً. لا تُسجَّل محتويات الرسائل في السجلات.
9. المعلومة الناقصة: اسأل المستخدم، لا تخمّن.

---

## 1. الهدف

1. الجرس يعرض **غير المقروء في Inbox وSpam** للحساب الحالي، مع رقم.
2. الضغط على صف يفتح **الرسالة نفسها** في مجلدها الصحيح.
3. إشعار ويندوز أصلي عند اكتشاف رسالة غير مقروءة جديدة أثناء المزامنة (Inbox وSpam)، مرة واحدة لكل رسالة.
4. إعدادات إشعارات حقيقية محفوظة في SQLite، مع زر اختبار.
5. لا عنصر واجهة بلا وظيفة.

### خارج النطاق

- فتح رسالة محددة بالضغط على توست ويندوز (غير مدعوم في Tauri على ويندوز؛ الضغط يركّز النافذة فقط).
- صوت مخصص، شارة شريط المهام، Do not disturb، كتم لكل حساب.
- إعادة تصميم الجرس.
- **المزامنة الخلفية** افتراضياً (انظر المرحلة 4 الاختيارية؛ لا تُنفَّذ دون موافقة المستخدم).

---

## 2. الوضع الحالي — حقائق مؤكدة من الكود (2026-11-29)

| العنصر | السلوك الآن | المرجع |
|---|---|---|
| الجرس | `IconButton` + `Bell`، العدد = غير المقروء في **Inbox فقط** | `mail-shell.tsx` ~164، ~331 |
| النافذة | أول 6 رسائل، والضغط يفتح Inbox فقط ولا يحدد الرسالة | `mail-shell.tsx` ~245، ~555 |
| تحديد الرسالة | `selectedId` **حالة محلية** داخل `InboxView` | `inbox.tsx` ~167 |
| الجرس ≤900px | مخفي | `styles.css` ~3578 |
| إعدادات Notifications | 5 مفاتيح + قائمة كلها شكلية (`defaultChecked`) | `settings.tsx` ~358 |
| `SettingSelect` | غير متحكَّم به: `{label, options: string[]}` فقط، بلا `value`/`onChange` | `settings.tsx` ~122 |
| مفتاح الحساب | شكلي | `accounts.tsx` ~198 |
| المزامنة | **عند الطلب فقط** لمجلد واحد، مع throttle 20 ثانية لكل (حساب، مجلد) | `sync.rs`، `commands.rs` ~57 |
| من يزامن أي مجلد؟ | `useMessages(account, refreshFolder)` في الـ shell والـ inbox → `list_messages` يزامن **المجلد المفتوح حالياً فقط** | `mail-shell.tsx` ~160 |
| استدعاءات `sync_account` | موضعان: `list_messages` (~57) و`save_draft` (~643) | `commands.rs` |
| الترقيات | آخر إصدار **11**، والخطوة 11 تكتب `SCHEMA_VERSION` (الثابت) | `db/migrations.rs` ~6، ~290 |
| الإعدادات في SQLite | `Database::setting(key)` و`set_setting(key, value)` موجودتان | `db/mod.rs` ~494 |
| آخر مزامنة | `Database::last_sync(account, folder) -> Option<DateTime>` | `db/mod.rs` ~476 |
| الرسالة المجلوبة | `FetchedMessage { provider_id, sender, subject, unread, ... }` | `providers/mod.rs` ~107 |
| إضافة الإشعارات | غير موجودة في `Cargo.toml` ولا `lib.rs` | |
| اختبارات الواجهة | لا يوجد مجلد `src/test`، و`vitest.config.ts` يشير إلى `src/test/setup.ts` غير الموجود | |
| `INSERT OR REPLACE` على `messages` | يمسح أي عمود إضافي → تتبّع الإشعار في جدول مستقل | `db/mod.rs` ~1451 |

---

## 3. ما صُحِّح عن `docs/bill.md` (ولماذا)

| # | المشكلة في bill.md | الحل هنا |
|---|---|---|
| 1 | **Spam لا يُزامَن إلا إذا فتحه المستخدم**؛ فإشعارات Spam المطلوبة لن تصل أبداً، والجرس لن يرى رسائل Spam | مزامنة مرافقة: عند مزامنة Inbox تُزامَن Spam بعدها (best-effort، تخضع للـ throttle) — المرحلة 3 |
| 2 | خط الأساس بـ `has_cached_messages(account)`: عند حساب جديد، Inbox تزامن أولاً فيصبح للحساب رسائل، فتُعتبر مزامنة Spam الأولى «غير أولى» وتنفجر عشرات الإشعارات | خط الأساس **لكل (حساب، مجلد)** عبر `last_sync(...).is_none()` قبل الاستبدال |
| 3 | رفع `SCHEMA_VERSION` إلى 12 يجعل خطوة v11 الحالية تكتب 12 (لأنها تستخدم الثابت) فتتخطى القاعدة الجديدة | تغيير خطوة v11 إلى الرقم الحرفي `11` وضبط `current = 11` قبل خطوة v12 |
| 4 | تمرير `AppHandle` إلى `sync_account` ليخلط المزامنة بالواجهة | `sync_account` تعيد `SyncReport` ولا تعرف شيئاً عن النوافذ؛ الإشعار يُستدعى من `list_messages` (ويُعاد استخدامه في المرحلة 4) |
| 5 | `SettingSelect` غير متحكَّم به، فلا يمكنه حفظ الاختيار | توسيعه بخاصيتي `value`/`onChange` اختياريتين دون كسر استخداماته الأخرى |
| 6 | نقل الاختيار إلى السياق يجعل `selectedMessageId` يبقى بعد مغادرة صفحة Inbox | تنظيفه في الـ shell عند مغادرة المسار `/` (وليس عند unmount، لأن StrictMode يشغّل التنظيف مرتين في التطوير) |
| 7 | اختبارات الواجهة في `src/test/` ولا يوجد المجلد ولا `setup.ts` | إنشاء `src/test/setup.ts` إن لزم، ووضع الاختبارات بجانب الملفات |
| 8 | مرجع `commands.rs:550` | الموضع الفعلي ~643 (`save_draft`) |
| 9 | «التوست لا يشترط أن تكون النافذة غير مركّزة» | مُبقى كما هو: المزامنة تحدث بفعل المستخدم، فنُشعر دائماً |

---

## 4. القرارات المعمارية

1. **مصدر الحقيقة للإعدادات: SQLite** (جدول `settings` الموجود)، لأن Rust هو من يقرر الإشعار.

   | المفتاح | القيم | الافتراضي |
   |---|---|---|
   | `notify.desktop` | `1` / `0` | `1` |
   | `notify.preview` | `1` / `0` | `1` |
   | `notify.scope` | `inbox_spam` / `inbox` / `spam` | `inbox_spam` |

2. **تتبّع ما أُشعر به:** جدول `notified_messages(message_id PK, account_id, notified_at)` بلا مفتاح أجنبي.
3. **خط الأساس:** (أ) أول مزامنة لـ(حساب، مجلد) تُسجَّل صامتة. (ب) ترقية v12 تسجّل **كل** الرسائل المخزّنة. (ج) الإشعارات معطّلة → تُسجَّل الجديدة صامتة (لا تراكم عند التفعيل).
4. **التجميع:** توست واحد لكل مجلد في كل مزامنة (حد أقصى اثنان). لا توست لكل رسالة.
5. **الجرس:** يعرض Inbox وSpam دائماً بغض النظر عن `notify.scope` (الأخير يخص التوست فقط).
6. **فتح الرسالة من الجرس:** `selectedMessageId` في `mail-context.tsx` بدل الحالة المحلية.
7. **الإشعار لا يدخل في `sync.rs`:** `sync_account` تعيد `SyncReport`؛ `commands::list_messages` تنادي `notify::notify_new_mail`.

---

## 5. المرحلة 0 — خط الأساس (بلا تعديل ملفات)

شغّل وأبلِغ بالنتائج:

```text
rustc --version          (المطلوب ≥ 1.90 لإضافة الإشعارات)
cargo check --manifest-path src-tauri/Cargo.toml
cargo test  --manifest-path src-tauri/Cargo.toml
npm run typecheck
npm run lint
npm test
```

وتحقق من: وجود `src/test/setup.ts`، وهل توجد أي اختبارات واجهة (توقّع: لا). إن فشل `npm test` بسبب غياب الملفات فأبلِغ فقط؛ تُصلَح في المرحلة 1.

**ينتهي عندما:** تُبلِغ بالنتائج.

---

## 6. المرحلة 1 — الجرس المفيد (React فقط)

### 6.1 `mail-context.tsx`

أضف إلى `MailContextValue` وإلى `MailProvider`:

```ts
selectedMessageId: string | null;
setSelectedMessageId: (value: string | null) => void;
```
(`useState<string | null>(null)`.)

### 6.2 `inbox.tsx`

- احذف `const [selectedId, setSelectedId] = useState(...)` (~167).
- اقرأ `{ selectedMessageId: selectedId, setSelectedMessageId: setSelectedId }` من `useMail()`؛ بهذا الاسم المستعار لا تتغير بقية الملف (~30 موضعاً).
- لا تغيّر Next/Previous ولا `closeMessage` ولا Escape.

### 6.3 ملف مساعد جديد `src/components/mail/notification-utils.ts`

```ts
import type { Mail } from "@/types/domain";   // استخدم نفس نوع الرسالة الذي يستورده mail-shell (MailMessage)

export function splitAlerts(messages: Mail[]) {
  const inbox = messages.filter((m) => m.unread && m.folder === "inbox");
  const spam = messages.filter((m) => m.unread && m.folder === "spam");
  return { inbox, spam, all: [...inbox, ...spam] };
}

const KNOWN: Record<string, string> = {
  inbox: "Inbox", spam: "Spam", sent: "Sent", drafts: "Drafts",
  archive: "Archive", trash: "Trash", starred: "Starred", important: "Important",
};
export function sidebarFolderName(folder: string): string {
  return KNOWN[folder] ?? "Inbox";
}
```

### 6.4 `mail-shell.tsx`

- المصدر: `const { inbox: inboxAlerts, spam: spamAlerts, all: alerts } = splitAlerts(messages);` و`alertTotal = alerts.length` (يستبدل `unreadInbox`/`unreadTotal` للجرس فقط؛ عدّاد Inbox في الشريط الجانبي يبقى كما هو).
- الزر: `aria-label` = `"5 unread messages — 3 in Inbox, 2 in Spam"` أو `"Notifications"`. شارة رقمية `<span className="notification-count">` بدل النقطة، و`99+` فوق 99.
- النافذة: العنوان `Notifications`؛ الوصف `"5 unread — 3 in Inbox, 2 in Spam"` أو `"You’re up to date."`؛ قسمان (Inbox ثم Spam) بحد 4 صفوف لكل قسم؛ وسم `Spam` على صفوف Spam؛ قسم فارغ يعرض `"Nothing unread in Spam."`. أبقِ بنية الصف الحالية (`notice-row`، `Avatar`).
- الضغط على صف:

```ts
function openNotification(message: MailMessage) {
  setAccount(message.accountId);
  selectFolder(sidebarFolderName(message.folder));
  setSelectedMessageId(message.id);
  setNotificationsOpen(false);
  if (path !== "/") void navigate({ to: "/" });
}
```

- تنظيف الاختيار عند مغادرة صفحة Inbox (بدل unmount):

```ts
useEffect(() => {
  if (path !== "/") setSelectedMessageId(null);
}, [path, setSelectedMessageId]);
```
- التذييل: زر `Mark all as read` (يستدعي `useMessageAction().mutate({ messageIds: alerts.map(m => m.id), action: "read" })` ثم يغلق النافذة، ويظهر فقط عند وجود رسائل) وزر `Open inbox` كما هو.
- افتح الجرس على ≤900px: احذف القاعدة `.header-actions > .notification-button { display: none }` (~3578) وتحقق أن الهيدر لا يدفع زر Compose.

### 6.5 `styles.css`

أضف `.notification-count` (شارة 15px مستديرة بلون `--primary`)، و`.notice-section`، و`.notice-section-head`، و`.notice-tag` (لون تحذيري خفيف لـ Spam). احذف `.notification-button.has-unread::after`. حافظ على `max-height` وتمرير القائمة. استخدم متغيرات الألوان الموجودة؛ لا ألوان جديدة غير ضرورية.

### 6.6 اختبارات واجهة

- أنشئ `src/test/setup.ts` إن لم يوجد (`import "@testing-library/jest-dom/vitest";`)، لأن `vitest.config.ts` يتطلبه.
- `src/components/mail/notification-utils.test.ts`: تقسيم Inbox/Spam وعدّهما، تجاهل المقروء والمجلدات الأخرى، و`sidebarFolderName` للمعروف والمجهول (المجهول → `"Inbox"`).

### 6.7 معايير القبول

- [ ] `npm run typecheck` و`lint` و`test` و`build` تنجح.
- [ ] الجرس يعرض مجموع Inbox + Spam برقم، وقسم Spam ظاهر عند وجود رسائل.
- [ ] الضغط على صف يفتح الرسالة في مجلدها (يدوي).
- [ ] `Mark all as read` يعمل على المجلدين.
- [ ] الجرس ظاهر عند 900px وأقل.
- [ ] Escape وزر X في وضع single ما زالا يعملان؛ والعودة إلى Inbox بعد زيارة صفحة أخرى لا تعيد فتح رسالة قديمة.
- [ ] ملاحظة للمستخدم: رسائل Spam لن تظهر في الجرس حتى تُزامَن Spam (تُصلح في المرحلة 3؛ قبلها تظهر فقط بعد زيارتها).

**توقف وأبلِغ.**

---

## 7. المرحلة 2 — الإعدادات الحقيقية + الإضافة + زر الاختبار

### 7.1 الإضافة

`src-tauri/Cargo.toml`: `tauri-plugin-notification = "2"`. في `lib.rs`: `.plugin(tauri_plugin_notification::init())` بجانب `window-state`، وأضف `mod notify;` لاحقاً في المرحلة 3 (ليس الآن). لا صلاحية في `capabilities/default.json` لأن الاستدعاء من Rust. ثبّت أن `cargo check` ينجح.

### 7.2 النموذج والقاعدة

`models.rs`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    pub desktop: bool,
    pub preview: bool,
    /// "inbox_spam" | "inbox" | "spam"
    pub scope: String,
}
```

`db/mod.rs`:

```rust
pub fn notification_settings(&self) -> Result<NotificationSettings, AppError>;
pub fn set_notification_settings(&self, s: &NotificationSettings) -> Result<(), AppError>;
```
القراءة عبر `setting()` مع افتراضيات عند الغياب أو القيمة غير الصالحة. الكتابة عبر `set_setting` وترفض أي `scope` خارج القيم الثلاث بـ `AppError::InvalidData`.

### 7.3 الأوامر (`commands.rs` + تسجيلها في `lib.rs`)

```rust
notification_settings() -> NotificationSettings
set_notification_settings(settings: NotificationSettings) -> ()
test_notification(app: tauri::AppHandle) -> ()
```
`test_notification` يرسل توست `MailFlow — test notification` مع نص يوضح أنه اختبار، ولا يتأثر بالمفاتيح. استخدم `use tauri_plugin_notification::NotificationExt;` ثم `app.notification().builder().title(..).body(..).show()`؛ وأعد الخطأ كـ `AppError::State` (هنا فقط يُعرض الخطأ للمستخدم، لأنه اختبار صريح).

### 7.4 الواجهة

- `domain.ts`: `NotificationScope`, `NotificationSettings`.
- `contracts.ts`: `getNotificationSettings()`, `setNotificationSettings(settings)`, `testNotification()`.
- `tauri-service.ts`: `invoke` لكل أمر. `mock-service.ts`: كائن في الذاكرة بالافتراضيات.
- `use-mail-data.ts`: `useNotificationSettings()` (`queryKey: ["notification-settings"]`)، `useSetNotificationSettings()` (يحدّث الكاش أو يبطله بعد النجاح)، `useTestNotification()`.
- `settings.tsx` قسم Notifications، **احذف** Notification sound وApp badge وDo not disturb:

  | العنصر | النوع | الأثر |
  |---|---|---|
  | Desktop notifications | `Switch` متحكَّم به | `desktop` |
  | Show message previews | `Switch` | `preview` |
  | Notify me about | قائمة: `Inbox and Spam` / `Inbox only` / `Spam only` | `scope` |
  | Send a test notification | `Button` | `test_notification` |

  وسطر واحد: «Windows controls the sound and Focus Assist for these notifications.» ووسّع `SettingSelect` بإضافة `value?`/`onChange?` (وخيارات `{value, label}` عند الحاجة) بحيث تبقى استخداماته الأخرى تعمل كما هي. عطّل العناصر أثناء الحفظ/التحميل.
- `accounts.tsx`: احذف مفتاح الإشعارات الشكلي من بطاقة الحساب (~195).

### 7.5 معايير القبول

- [ ] `cargo check`، `cargo test`، `npm run typecheck`/`lint`/`test` تنجح.
- [ ] اختبار وحدة: كتابة ثم قراءة الإعدادات؛ رفض `scope` غير صالح؛ الافتراضيات عند غياب القيم.
- [ ] يدوي: التغييرات تبقى بعد إعادة التشغيل، وزر الاختبار يُظهر توست (باسم PowerShell في التطوير).
- [ ] لا مفتاح ظاهر بلا أثر.

**توقف وأبلِغ.**

---

## 8. المرحلة 3 — إشعارات المزامنة (v12 + Spam المرافقة)

### 8.1 قاعدة البيانات — الإصدار 12 (انتبه للفخ)

في `db/migrations.rs`:

1. `const SCHEMA_VERSION: i64 = 12;`
2. **خطوة v11 الحالية** تكتب `SCHEMA_VERSION`؛ غيّرها إلى الرقم الحرفي `11` وأضف `current = 11;` بعد `commit()`، وإلا ستكتب 12 وتُتخطى خطوة v12.
3. أضف:

```rust
const SCHEMA_V12: &str = r#"
CREATE TABLE notified_messages (
  message_id  TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL,
  notified_at TEXT NOT NULL
);
CREATE INDEX idx_notified_account ON notified_messages(account_id);

-- Baseline: every message already cached counts as notified, so installing
-- this version never fires a toast for old mail.
INSERT OR IGNORE INTO notified_messages (message_id, account_id, notified_at)
  SELECT id, account_id, datetime('now') FROM messages;
"#;

if current < 12 {
    let transaction = connection.transaction()?;
    transaction.execute_batch(SCHEMA_V12)?;
    transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    transaction.commit()?;
}
```

### 8.2 دوال `db/mod.rs`

```rust
pub fn unnotified_messages(&self, ids: &[String]) -> Result<Vec<String>, AppError>; // دفعات ≤ 500 لحد SQLite
pub fn mark_notified(&self, ids: &[String]) -> Result<(), AppError>;                // INSERT OR IGNORE داخل معاملة
pub fn prune_notified(&self, days: i64) -> Result<(), AppError>;                    // يحذف الأقدم فقط
```
(لا `has_cached_messages`؛ خط الأساس من `last_sync`.)

### 8.3 `SyncReport` في `sync.rs` (بلا أي معرفة بالواجهة)

```rust
#[derive(Debug, Default)]
pub struct SyncReport {
    /// True when this (account, folder) had never been synced before.
    pub first_sync: bool,
    /// Unread messages on the newest page that was just fetched.
    pub unread: Vec<UnreadMail>,
}

#[derive(Debug, Clone)]
pub struct UnreadMail { pub provider_id: String, pub sender: String, pub subject: String }
```

- `sync_account` و`sync_inner` تعيدان `Result<SyncReport, AppError>`. مسارات التخطي (المزوّد غير مدعوم، بدأت مزامنة أخرى، المجلد غير مدعوم، throttle) تعيد `SyncReport::default()`.
- في `sync_inner` احسب `let first_sync = database.last_sync(&account.id, folder)?.is_none();` **قبل** `replace_folder`، ثم بعد نجاحه ابنِ `unread` من `page.messages` حيث `unread == true`.
- `load_more` لا يُشعر (بريد قديم). المنادون الحاليون يستخدمون `let _ =` فلا يتأثرون.

### 8.4 `src-tauri/src/notify.rs` (وسجّل `mod notify;` في `lib.rs`)

```rust
use tauri_plugin_notification::NotificationExt;

pub struct NewMail { pub folder: &'static str, pub sender: String, pub subject: String }
pub struct Toast   { pub title: String, pub body: String }

/// Pure: no database, no window. Unit-tested.
pub fn plan_toasts(mail: &[NewMail], preview: bool) -> Vec<Toast>;

pub fn notify_new_mail(
    app: &tauri::AppHandle, database: &Database,
    account_id: &str, folder: &str, report: &SyncReport,
) -> Result<(), AppError>;
```

**قواعد `plan_toasts`:** تجميع حسب المجلد، توست واحد لكل مجلد (حد أقصى اثنان). رسالة واحدة: عنوان `Inbox — new message` أو `Spam — new message`؛ عدة رسائل: `Inbox — 3 new messages`. `preview=true`: النص `Sender: Subject`، وعند التعدد `Sender1, Sender2 +2 more`؛ `preview=false`: `3 new messages`. قصّ الموضوع عند 80 حرفاً والمرسل عند 40 **على حدود الأحرف** (`chars()`، لا `slice` على بايت). لا يُدرج نص الرسالة أبداً.

**تدفق `notify_new_mail`:**
1. إن لم يكن `folder` أحد `inbox`/`spam` → خروج.
2. اقرأ `NotificationSettings`.
3. المرشّحون: `report.unread`، والمجلد داخل `scope`.
4. المعرّفات = `format!("{}:{}", account_id, provider_id)`.
5. `unnotified = database.unnotified_messages(&ids)?`.
6. `database.mark_notified(&unnotified)?` — **دائماً** (حتى مع التعطيل أو خط الأساس).
7. إن كان `report.first_sync` أو `!desktop` أو `unnotified` فارغة → خروج.
8. اعرض التوستات: `let _ = app.notification().builder().title(..).body(..).show();` (الفشل يُتجاهل).
9. `let _ = database.prune_notified(90);`

> ملاحظة: لا تحسب `scope` في الجرس؛ هو للتوست فقط.

### 8.5 الربط في `commands.rs`

`list_messages` تأخذ `app: tauri::AppHandle` (extractor):

```rust
for account in &accounts {
    if let Ok(report) = sync::sync_account(&database, &session, account, &folder, force).await {
        let _ = notify::notify_new_mail(&app, &database, &account.id, &folder, &report);
    }
    // Spam never syncs unless it is opened, so Inbox drags it along: the bell
    // and the toasts need its rows. Throttled per folder; errors are ignored.
    if folder == "inbox" {
        if let Ok(report) = sync::sync_account(&database, &session, account, "spam", force).await {
            let _ = notify::notify_new_mail(&app, &database, &account.id, "spam", &report);
        }
    }
}
```

`save_draft` يبقى `let _ = sync_account(...)` بلا إشعار. (تكلفة المزامنة المرافقة: نداء قائمة واحد إضافي لكل مزامنة Inbox، يخضع للـ throttle؛ إن اشتكى المستخدم قيّده بـ `scope` يتضمن Spam.)

### 8.6 اختبارات Rust

`notify.rs`: (1) رسالة واحدة → عنوان/نص صحيحان، (2) ثلاث رسائل → تجميع وعدّ، (3) `preview=false` بلا أسماء ولا مواضيع، (4) القصّ لا يقطع حرفاً عربياً أو إيموجي، (5) Inbox وSpam معاً → توستان لا أكثر، (6) مجلد غير مدعوم → لا شيء.
`db`: (7) `mark_notified` ثم `unnotified_messages` → فارغ، (8) `mark_notified` مرتين بلا خطأ، (9) `prune_notified` يحذف القديم فقط، (10) ترقية من v11 إلى v12 تسجّل كل الصفوف وتبقى `user_version == 12`. اتبع نمط اختبارات قاعدة البيانات الموجود إن وُجد، وإلا استخدم اتصالاً مؤقتاً.

### 8.7 معايير القبول

- [ ] `cargo check` و`cargo test` ينجحان.
- [ ] رسالة جديدة غير مقروءة في Inbox → توست واحد؛ في Spam → توست Spam.
- [ ] إعادة المزامنة لا تكرر الإشعار.
- [ ] أول مزامنة لحساب جديد، **ولكل من Inbox وSpam**، لا تُنتج توست.
- [ ] الترقية من v11 لا تُشعر ببريد قديم، وخطوة v11 لم تعد تكتب 12.
- [ ] تعطيل `Desktop notifications` يوقف العرض، وتفعيله لاحقاً لا يُشعر بالقديم.
- [ ] `Inbox only` يمنع Spam، و`Spam only` يمنع Inbox.
- [ ] فشل الإشعار لا يظهر كخطأ مزامنة.
- [ ] رسائل Spam تظهر الآن في الجرس بعد مزامنة Inbox.

**توقف وأبلِغ.**

---

## 9. المرحلة 4 — مزامنة خلفية (اختيارية، تتطلب موافقة المستخدم)

> **لا تبدأ هذه المرحلة قبل أن يوافق المستخدم صراحةً.** بدونها لا تصل الإشعارات إلا أثناء استخدام التطبيق (المزامنة عند الطلب)، وهذا حد معروف في المرحلتين السابقتين.

التصميم المقترح (للمناقشة قبل التنفيذ):

- مهمة `tauri::async_runtime::spawn` في `setup` تدور كل **5 دقائق** (`tokio::time::interval`؛ ميزة `time` و`rt` مفعّلتان في `Cargo.toml`).
- لكل حساب حقيقي غير `needs_reconnect`: `sync_account(.., "inbox", false)` ثم `"spam"`، ثم `notify_new_mail` — نفس منطق §8.5 (يُستخلص في دالة مشتركة).
- تعمل فقط إن كان `notify.desktop = 1`، وتحترم `session.begin_sync` (لا مزامنتان معاً).
- بعد كل جولة تُصدر حدثاً `mailflow://synced`، وتستمع له الطبقة `src/services` لتُبطل `queryKey ["messages"]`، حتى يتحدّث الجرس دون تدخل.
- كل ما سبق قابل للإيقاف بمفتاح في الإعدادات (`notify.background`). **اسأل المستخدم** عن الفاصل الزمني وهل يريد المفتاح.

---

## 10. المرحلة 5 — التوثيق والفحص النهائي

| الملف | ما يُضاف |
|---|---|
| `README.md` §4.8 | الجرس: Inbox + Spam، العدد، فتح الرسالة، تعليم الكل كمقروء |
| `README.md` §4.10 | إعدادات الإشعارات الحقيقية وزر الاختبار |
| `README.md` §5.2 | أوامر `notification_settings`, `set_notification_settings`, `test_notification`، وتغيّر `list_messages` (إشعارات + Spam المرافقة) |
| `README.md` §6 | الإصدار v12 وجدول `notified_messages` (وتحديث عنوان "schema v11") |
| `README.md` §11 | التوست في التطوير باسم PowerShell، لا فتح رسالة من التوست، لا مزامنة خلفية (إلا إن نُفّذت المرحلة 4) |
| `README.md` §14 | مدخل تغيير بالتاريخ |
| `AGENTS.md` | الإعدادات في SQLite، الجدول المستقل، خط الأساس لكل (حساب، مجلد)، `SyncReport`، Spam المرافقة، لا فشل مزامنة بسبب إشعار، تحذير خطوة v11 |
| `docs/bellplan.md` | هذه الخطة |

الفحص الكامل: `cargo check`، `cargo test`، `npm run typecheck`، `npm run lint`، `npm test`، `npm run build`.

---

## 11. المخاطر والحدود

| الخطر | الأثر | التخفيف |
|---|---|---|
| توست التطوير باسم PowerShell | شكل غير نهائي | موثّق؛ الاسم والأيقونة الصحيحان بعد `npm run tauri build` والتثبيت |
| لا مزامنة خلفية (قبل المرحلة 4) | لا إشعار أثناء الخمول | موثّق |
| Focus Assist يكتم التوست | يبدو معطلاً | سطر في الإعدادات |
| 3 توستات كحد في ويندوز | فقدان إشعارات | حد اثنين |
| رسالة تنتقل Inbox ↔ Spam | إشعار مكرر | `notified_messages` |
| Gmail Inbox يتضمن Promotions/Social | ضوضاء | `Inbox only` أو مرشّحات لاحقة (غير مشمولة) |
| Spam كثيرة | ضوضاء | `Inbox only` |
| `INSERT OR REPLACE` على `messages` | فقدان حالة | جدول مستقل |
| حذف قاعدة البيانات | إشعار بالقديم | خط الأساس لكل (حساب، مجلد) |
| خصوصية التوست | يظهر المرسل والموضوع | مفتاح preview، ولا نص رسالة أبداً |
| خطوة v11 تكتب الثابت | تخطّي v12 | إصلاح صريح في §8.1 |

---

## 12. معايير القبول النهائية

- الجرس يعرض عدداً حقيقياً لغير المقروء في Inbox وSpam، وكل صف يفتح رسالته في مجلدها.
- توست ويندوز لرسائل Inbox وSpam الجديدة، مرة واحدة لكل رسالة، ويحترم الإعدادات.
- لا انفجار إشعارات عند إضافة حساب أو ترقية القاعدة، ولا لكل من Inbox وSpam.
- الإعدادات تُحفظ وتؤثر فعلاً، ولا مفتاح بلا وظيفة، وزر الاختبار يعمل.
- لا فشل مزامنة بسبب إشعار.
- التوثيق محدّث، والفحوص خضراء.
