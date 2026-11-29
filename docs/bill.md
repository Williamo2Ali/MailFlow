# خطة تطوير جرس الإشعارات — MailFlow

> **الحالة:** خطة معتمدة للتنفيذ، لم يُعدَّل أي كود بعد.
> **النطاق:** المراحل الثلاث معاً: الجرس المفيد، الإعدادات الحقيقية، إشعارات ويندوز.
> **الملف النهائي:** يُنسخ إلى `docs/bill.md` عند بدء التنفيذ.
> **التاريخ:** 2026-11-29

---

## 1. الهدف

تحويل الجرس من أيقونة تفتح قائمة ثابتة إلى **مركز إشعارات حقيقي**:

1. يعرض غير المقروء في **Inbox وSpam** للحساب الحالي، مع عدد واضح.
2. الضغط على أي صف **يفتح الرسالة نفسها** في القراءة، لا قائمة Inbox فقط.
3. إشعارات **ويندوز أصلية** تصل عند اكتشاف رسالة غير مقروءة جديدة أثناء المزامنة، في Inbox وSpam.
4. إعدادات إشعارات **تعمل فعلاً** وتُحفظ، مع زر اختبار.
5. لا عنصر واجهة بلا وظيفة: كل مفتاح ظاهر له أثر حقيقي.

### خارج النطاق (صراحةً)

- فتح رسالة محددة بالضغط على إشعار ويندوز — غير مدعوم في Tauri على ويندوز (الأزرار والـ actions للجوال فقط). الضغط يركّز النافذة، والجرس هو وسيلة الوصول.
- مزامنة دورية في الخلفية. المزامنة تبقى عند الطلب، لذا الإشعار يظهر عند اكتشاف بريد جديد خلال مزامنة (فتح مجلد، تحديث، إرسال).
- كتم لكل حساب، وصوت مخصص، وشارة على شريط المهام، وDo not disturb. تُذكر كأعمال لاحقة ولا تُعرض كمفاتيح وهمية.
- تحسينات شكلية للجرس خارج ما يلزم لعمله (لا إعادة تصميم).

---

## 2. الوضع الحالي — حقائق مؤكدة من الكود

| العنصر | السلوك الآن | المرجع |
|---|---|---|
| زر الجرس | `IconButton` بأيقونة `Bell`، تسمية `"N unread emails"` | `mail-shell.tsx:330` |
| المؤشر | نقطة خضراء 5px عبر `::after` عند وجود غير مقروء | `styles.css:311` |
| مصدر العدد | غير المقروء في **Inbox فقط** للحساب الحالي | `mail-shell.tsx:164` |
| النافذة | أول 6 رسائل، بلا تجميع ولا "عرض الكل" | `mail-shell.tsx:167`, `:555` |
| الضغط على صف | يفتح Inbox ويغلق النافذة، **لا يفتح الرسالة** | `mail-shell.tsx:245` |
| الشاشات ≤900px | الجرس مخفي تماماً | `styles.css:3560` |
| إعدادات Notifications | 5 مفاتيح + قائمة، كلها `defaultChecked` بلا حالة | `settings.tsx:363-389` |
| مفتاح الحساب | شكلي أيضاً | `accounts.tsx:198` |
| Rust | لا `tauri-plugin-notification`، لا toast، لا صوت | `Cargo.toml`, `lib.rs` |
| التحديث | لا polling؛ العدد يتغيّر عند المزامنة فقط | `sync.rs` |

**قيود تقنية مؤكدة:**

- إضافة إشعارات Tauri على ويندوز: «تعمل للتطبيقات المثبّتة فقط. في التطوير تظهر باسم PowerShell وأيقونته».
- الإضافة تحتاج Rust ≥ 1.90؛ الجهاز عليه **1.99.1** ✅.
- `INSERT OR REPLACE` على جدول `messages` (`db/mod.rs:1451`) يمسح أي عمود يُضاف إلى الصف، لذا تتبّع «تم الإشعار» يجب أن يكون **جدولاً مستقلاً**.
- `sync_account` لا يملك `AppHandle` حالياً؛ يجب تمريره من `commands.rs:57` و`:550`.

---

## 3. القرارات المعمارية

### 3.1 مصدر الحقيقة للإعدادات: SQLite

Rust هو من يقرر الإشعار، لذا لا يمكن أن تعيش الإعدادات في `localStorage` وحدها. تُحفظ في جدول `settings` الموجود:

| المفتاح | القيم | الافتراضي |
|---|---|---|
| `notify.desktop` | `1` / `0` | `1` |
| `notify.preview` | `1` / `0` | `1` |
| `notify.scope` | `inbox_spam` / `inbox` / `spam` | `inbox_spam` |

الواجهة تقرأها عبر أمر وتكتبها عبر أمر؛ لا نسخ مزدوج.

### 3.2 تتبّع ما أُشعر به: جدول `notified_messages`

مفتاحه `messages.id` (`"<account>:<provider_id>"`)، بلا مفتاح أجنبي، لأن حذف الرسالة من الكاش لا يجب أن يسمح بإشعارها مجدداً إن عادت.

### 3.3 خط الأساس (Baseline)

- **أول مزامنة لحساب جديد:** تُسجَّل كل الرسائل كـ «تم الإشعار» بلا عرض، حتى لا ينفجر الجهاز بعشرات الإشعارات عند إضافة حساب.
- **الترقية إلى v12:** تُسجَّل **كل** الرسائل المخزّنة مسبقاً، لا غير المقروء فقط، حتى لا يُشعر بأي بريد قديم عند أول تشغيل بعد التحديث.
- **الإشعارات معطّلة:** تُسجَّل الرسائل الجديدة كـ «تم الإشعار» بلا عرض، حتى لا تتراكم وتنفجر عند التفعيل لاحقاً.

### 3.4 تجميع الإشعارات

إشعار واحد لكل مجلد في كل مزامنة، بحد أقصى **إشعارين** (Inbox وSpam). لا إشعار لكل رسالة: المزامنة قد تجلب 25 رسالة، وويندوز يعرض 3 توستات ثم يحوّل الباقي إلى Action Center.

### 3.5 فتح الرسالة من الجرس

`selectedId` محلي داخل `InboxView`، فلا يستطيع الـ shell تحديد رسالة. يُنقل إلى `mail-context.tsx` كـ `selectedMessageId` + `setSelectedMessageId`، ويقرأه `InboxView` بدل الحالة المحلية. عند الضغط على إشعار:

```
setAccount(message.accountId)
setFolder(sidebarFolderName(message.folder))   // Inbox أو Spam
setSelectedMessageId(message.id)
```

فيُفتح المجلد الصحيح والرسالة محددة. هذا يفيد لاحقاً أي فتح بريد من خارج القائمة.

### 3.6 لا إشعار أثناء التركيز؟

المزامنة تحدث بفعل المستخدم (فتح مجلد/تحديث)، فالنافذة تكون في المقدمة دائماً. شرط «لا تُشعر إذا كانت النافذة في المقدمة» كان سيمنع كل الإشعارات عملياً. لذلك: **نُشعر دائماً** ما دام الإعداد مفعّلاً. خيار «الهدوء أثناء التركيز» يُؤجَّل مع المزامنة الخلفية.

---

## 4. المرحلة 1 — الجرس المفيد (React فقط)

### 4.1 `src/components/mail/mail-context.tsx`

- إضافة إلى `MailContextValue`:
  ```ts
  selectedMessageId: string | null;
  setSelectedMessageId: (value: string | null) => void;
  ```
- الحالة `useState<string | null>(null)` داخل `MailProvider`.

### 4.2 `src/components/mail/inbox.tsx`

- حذف `const [selectedId, setSelectedId] = useState(...)`.
- قراءة `selectedMessageId` و`setSelectedMessageId` من `useMail()`.
- استبدال كل `selectedId` بـ `selectedMessageId` وكل `setSelectedId` بـ `setSelectedMessageId`.
- `closeMessage` يبقى كما هو لكن ينادي `setSelectedMessageId(null)`.
- لا تغيير في Next/Previous أو الإجراءات.

### 4.3 `src/components/mail/mail-shell.tsx`

**المصدر:**
```ts
const alerts = messages.filter(
  (m) => m.unread && (m.folder === "inbox" || m.folder === "spam"),
);
const inboxAlerts = alerts.filter((m) => m.folder === "inbox");
const spamAlerts = alerts.filter((m) => m.folder === "spam");
const alertTotal = alerts.length;
```

**الزر:**
- `aria-label`: `"5 unread messages — 3 in Inbox, 2 in Spam"` أو `"Notifications"`.
- شارة رقمية بدل النقطة: `<span className="notification-count">5</span>`، و`99+` فوق 99.

**النافذة:**
- العنوان: `Notifications`.
- الوصف: `"5 unread — 3 in Inbox, 2 in Spam"` أو `"You're up to date."`.
- قسمان مستقلان:
  ```
  Inbox   3
    [صف] [صف] [صف]
  Spam    2
    [صف] [صف]
  ```
- كل قسم يعرض حتى **4 صفوف**، ثم زر `See all` يفتح ذلك المجلد.
- صف Spam يحمل وسم `Spam` بلون تحذيري، ليُعرف المصدر داخل القائمة المختلطة.
- صف الرسالة: الصورة، المرسل، الموضوع، الوقت — كما هو الآن.

**الضغط على صف:**
```ts
function openNotification(message: MailMessage) {
  setAccount(message.accountId);
  selectFolder(sidebarFolderName(message.folder));
  setSelectedMessageId(message.id);
  setNotificationsOpen(false);
  if (path !== "/") void navigate({ to: "/" });
}
```
مع دالة مساعدة:
```ts
function sidebarFolderName(folder: string): string {
  const known: Record<string, string> = {
    inbox: "Inbox", spam: "Spam", sent: "Sent", drafts: "Drafts",
    archive: "Archive", trash: "Trash", starred: "Starred", important: "Important",
  };
  return known[folder] ?? "Inbox";
}
```

**أزرار التذييل:**
- `Mark all as read` — يستدعي `useMessageAction` على كل معرّفات `alerts`، ثم يُغلق النافذة. يظهر فقط عند وجود رسائل.
- `Open inbox` — كما هو.
- قسم فارغ: `"Nothing unread in Spam."` بدل إخفاء القسم كلياً، ليبقى واضحاً أن Spam مُراقَب.

**الظهور على الشاشات الصغيرة:**
- حذف `.header-actions > .notification-button { display: none }` من `styles.css:3560`.
- التحقق من اتساع الهيدر عند 900px وعدم دفع زر Compose.

### 4.4 `src/styles.css`

```css
.notification-count {
  position: absolute;
  top: 1px;
  right: 0;
  min-width: 15px;
  height: 15px;
  padding: 0 4px;
  border-radius: 999px;
  background: var(--primary);
  color: #fff;
  font-size: 9px;
  font-weight: 700;
  line-height: 15px;
  text-align: center;
  border: 2px solid var(--background);
  box-sizing: content-box;
}
.notice-section { padding: 6px 0; }
.notice-section-head {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 4px 9px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--muted-foreground);
}
.notice-tag {
  margin-left: auto;
  padding: 1px 6px;
  border-radius: 4px;
  font-size: 9px;
  font-weight: 600;
  color: var(--destructive, #b42318);
  background: color-mix(in oklch, var(--destructive, #b42318) 12%, transparent);
}
```

- حذف `.notification-button.has-unread::after` أو إبقاؤه غير مستخدم — يُفضَّل حذفه.
- الحفاظ على `max-height` وتمرير القائمة.

### 4.5 معايير قبول المرحلة 1

- [ ] الجرس يعرض مجموع Inbox + Spam، ويظهر الرقم.
- [ ] قسم Spam ظاهر عند وجود رسائل، ووسمه واضح.
- [ ] الضغط على صف يفتح الرسالة في مجلدها الصحيح (Inbox أو Spam).
- [ ] `Mark all as read` يعمل على المجلدين ويحدّث الشارة.
- [ ] الجرس ظاهر عند 900px وأقل.
- [ ] `Escape`/`X` في وضع single ما زالا يعملان بعد نقل الحالة إلى السياق.

---

## 5. المرحلة 2 — إعدادات حقيقية

### 5.1 نموذج Rust

`src-tauri/src/models.rs`:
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

### 5.2 قراءة/كتابة في قاعدة البيانات

`src-tauri/src/db/mod.rs`:
```rust
pub fn notification_settings(&self) -> Result<NotificationSettings, AppError>;
pub fn set_notification_settings(&self, settings: &NotificationSettings) -> Result<(), AppError>;
```
- القراءة تستخدم `setting()` مع افتراضيات عند الغياب أو القيمة غير الصالحة.
- الكتابة تتحقق من `scope` وترفض أي قيمة أخرى (`AppError::InvalidData`).

### 5.3 أوامر Tauri

`src-tauri/src/commands.rs` + `lib.rs`:
```rust
notification_settings() -> NotificationSettings
set_notification_settings(settings: NotificationSettings) -> ()
test_notification(app: AppHandle) -> ()
```
`test_notification` يرسل توستاً بعنوان `MailFlow — test notification` ونص يوضح أنه اختبار، ولا يتأثر بمفتاح التشغيل حتى يثبت أن النظام يستقبل الإشعارات.

### 5.4 طبقة الخدمات

`src/types/domain.ts` (أو ملف الأنواع المجاور):
```ts
export type NotificationScope = "inbox_spam" | "inbox" | "spam";
export type NotificationSettings = {
  desktop: boolean;
  preview: boolean;
  scope: NotificationScope;
};
```

`src/services/contracts.ts`:
```ts
getNotificationSettings(): Promise<NotificationSettings>;
setNotificationSettings(settings: NotificationSettings): Promise<void>;
testNotification(): Promise<void>;
```

`tauri-service.ts`: `invoke` مباشر.
`mock-service.ts`: كائن في الذاكرة بالافتراضيات، و`testNotification` يطبع رسالة فقط.

### 5.5 Hooks

`src/hooks/use-mail-data.ts`:
```ts
export function useNotificationSettings(): UseQueryResult<NotificationSettings>;
export function useSetNotificationSettings(): UseMutationResult<...>;
export function useTestNotification(): UseMutationResult<...>;
```
- `queryKey: ["notification-settings"]`.
- بعد الحفظ: `invalidateQueries` (أو تحديث متفائل) حتى تعكس الصفحة الحالة الحقيقية.

### 5.6 صفحة الإعدادات

`src/routes/settings.tsx` — قسم Notifications:

| العنصر | النوع | الأثر |
|---|---|---|
| Desktop notifications | Switch | `notify.desktop` |
| Show message previews | Switch | `notify.preview` |
| Notify me about | Select: `Inbox and Spam` / `Inbox only` / `Spam only` | `notify.scope` |
| Send a test notification | Button | `test_notification` |

- حذف المفاتيح غير المنفّذة: **Notification sound**، **App badge**، **Do not disturb**. يُضاف سطر واحد: «Windows controls the sound and Focus Assist for these notifications.»
- إظهار حالة التحميل/الحفظ، وتعطيل الزر أثناء الطلب.
- `Notify me about` الافتراضي **Inbox and Spam** ليطابق طلبك.

`src/routes/accounts.tsx`:
- حذف مفتاح Notifications الشكلي من بطاقة الحساب، أو تعطيله بنص `Per-account mute — later`. المفضّل الحذف حتى لا يبقى مفتاح بلا وظيفة.

### 5.7 معايير قبول المرحلة 2

- [ ] تغيير أي مفتاح يبقى بعد إعادة التشغيل.
- [ ] Rust يقرأ نفس القيمة (اختبار وحدة).
- [ ] `test_notification` يظهر توست ويندوز (باسم PowerShell في وضع التطوير).
- [ ] لا يوجد مفتاح ظاهر بلا أثر.
- [ ] `Notify me about = Inbox only` يمنع إشعارات Spam فعلاً.

---

## 6. المرحلة 3 — إشعارات ويندوز

### 6.1 الاعتماديات والتسجيل

`src-tauri/Cargo.toml`:
```toml
tauri-plugin-notification = "2"
```

`src-tauri/src/lib.rs`:
```rust
.plugin(tauri_plugin_notification::init())
```
قبل `.setup(...)`.

`src-tauri/capabilities/default.json`:
- لا حاجة لصلاحية لأن النداء من Rust، لا من الويب.
- إن أُضيف لاحقاً زر JS مباشر، تُضاف `"notification:default"`. يُوثَّق ذلك في README.

### 6.2 قاعدة البيانات — الإصدار 12

`src-tauri/src/db/migrations.rs`:

```rust
const SCHEMA_VERSION: i64 = 12;

const SCHEMA_V12: &str = r#"
CREATE TABLE notified_messages (
  message_id  TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL,
  notified_at TEXT NOT NULL
);

CREATE INDEX idx_notified_account ON notified_messages(account_id);

-- Baseline for the upgrade: every row already cached is treated as notified,
-- so installing v12 never fires a toast for old mail.
INSERT OR IGNORE INTO notified_messages (message_id, account_id, notified_at)
  SELECT id, account_id, datetime('now') FROM messages;
"#;
```

خطوة الترقية تُضاف بنفس نمط `if current < 12` الموجود.

### 6.3 دوال قاعدة البيانات

`db/mod.rs`:
```rust
/// Every message id in `ids` that has never produced a notification.
pub fn unnotified_messages(&self, ids: &[String]) -> Result<Vec<String>, AppError>;

/// Records ids as notified; idempotent.
pub fn mark_notified(&self, ids: &[String]) -> Result<(), AppError>;

/// True when this account already has cached mail (i.e. not its first sync).
pub fn has_cached_messages(&self, account_id: &str) -> Result<bool, AppError>;

/// Drops rows older than `days`; called once per sync, cheap.
pub fn prune_notified(&self, days: i64) -> Result<(), AppError>;
```
- `unnotified_messages`: استعلام واحد بـ `IN (?,?,…)` على دفعات ≤ 500 لتجنّب حد SQLite.
- `mark_notified`: `INSERT OR IGNORE` داخل معاملة.
- `prune_notified(90)`: يحذف القديم فقط، لا يؤثر على الرسائل الحالية.

### 6.4 وحدة `src-tauri/src/notify.rs`

```rust
pub struct NewMail {
    pub folder: &'static str, // "inbox" | "spam"
    pub sender: String,
    pub subject: String,
}

pub struct Toast {
    pub title: String,
    pub body: String,
}

/// Pure: no database, no window. Unit-tested.
pub fn plan_toasts(mail: &[NewMail], preview: bool) -> Vec<Toast>;

pub fn notify_new_mail(
    app: &tauri::AppHandle,
    database: &Database,
    account: &StoredAccount,
    folder: &str,
    fetched: &[FetchedMessage],
    baseline: bool,
) -> Result<(), AppError>;
```

**قواعد `plan_toasts`:**
- تجميع حسب المجلد، بحد أقصى توست لكل مجلد.
- رسالة واحدة: العنوان `Inbox — new message` / `Spam — new message`.
- عدة رسائل: `Inbox — 3 new messages`.
- `preview = true`: النص `Sender: Subject`، وعند التعدد `Sender1, Sender2 +2 more`.
- `preview = false`: `3 new messages`.
- قصّ الموضوع عند 80 حرفاً والمرسل عند 40، على حدود الأحرف (لا `slice` على بايت).
- لا يُدرج نص الرسالة أبداً — الخصوصية.

**تدفق `notify_new_mail`:**
1. إن لم يكن `folder` أحد `inbox`/`spam` → خروج.
2. قراءة `NotificationSettings`.
3. المرشّحون: `fetched` حيث `unread == true` و`folder` داخل النطاق المختار.
4. معرّفاتهم = `format!("{}:{}", account.id, provider_id)`.
5. `unnotified = database.unnotified_messages(&ids)`.
6. `database.mark_notified(&unnotified)` — **دائماً**، حتى لو الإشعارات معطّلة أو baseline.
7. إن كان `baseline` أو `!desktop` أو `unnotified.is_empty()` → خروج.
8. `plan_toasts` ثم عرض كل توست:
   ```rust
   let _ = app.notification()
       .builder()
       .title(toast.title)
       .body(toast.body)
       .show();
   ```
   فشل الإشعار **لا يفشل المزامنة** أبداً.

### 6.5 تعديل المزامنة

`sync.rs`:
```rust
pub async fn sync_account(
    app: &tauri::AppHandle,
    database: &Database,
    session: &Session,
    account: &StoredAccount,
    folder: &str,
    force: bool,
) -> Result<(), AppError>
```
داخل `sync_inner`:
```rust
let baseline = !database.has_cached_messages(&account.id)?;
// ... fetch ...
database.replace_folder(...)?;
// ...
if folder == "inbox" || folder == "spam" {
    let _ = notify::notify_new_mail(app, database, account, folder, &page.messages, baseline);
}
```
- `notify` بعد نجاح `replace_folder` فقط.
- `baseline` يُحسب **قبل** الاستبدال.
- `load_more` لا يُشعر (بريد قديم).

`commands.rs`:
- `list_messages` يضيف `app: AppHandle` ويمرّره.
- `save_draft` كذلك (المجلد `drafts` لا يُشعر).

### 6.6 نص الإشعارات (أمثلة)

| الحالة | العنوان | النص (preview مفعّل) |
|---|---|---|
| رسالة Inbox واحدة | `Inbox — new message` | `Sarah Johnson: Website redesign — ready for review` |
| 3 في Inbox | `Inbox — 3 new messages` | `Sarah Johnson, Olivia Parker +1 more` |
| رسالة Spam واحدة | `Spam — new message` | `Prize Dept: You have won` |
| 2 في Spam | `Spam — 2 new messages` | `Sender A, Sender B` |
| preview مغلق | `Inbox — 3 new messages` | `3 new messages` |

### 6.7 معايير قبول المرحلة 3

- [ ] رسالة جديدة غير مقروءة في Inbox → توست واحد.
- [ ] رسالة جديدة في Spam → توست واحد، بعنوان Spam.
- [ ] إعادة المزامنة لا تكرر الإشعار (جدول `notified_messages`).
- [ ] أول مزامنة بعد إضافة حساب لا تُنتج وطيساً.
- [ ] الترقية من v11 لا تُشعر ببريد قديم.
- [ ] تعطيل `Desktop notifications` يوقف العرض، والتفعيل لاحقاً لا يُشعر بالقديم.
- [ ] `Inbox only` يمنع Spam، و`Spam only` يمنع Inbox.
- [ ] فشل الإشعار لا يظهر كخطأ مزامنة.
- [ ] قراءة رسالة ثم إعادة المزامنة لا تُشعر بها.

---

## 7. تغييرات TypeScript المشتركة

| الملف | التغيير |
|---|---|
| `src/types/domain.ts` | `NotificationScope`, `NotificationSettings` |
| `src/services/contracts.ts` | 3 دوال جديدة |
| `src/services/tauri-service.ts` | `invoke` لكل أمر |
| `src/services/mock-service.ts` | تنفيذ في الذاكرة |
| `src/hooks/use-mail-data.ts` | `useNotificationSettings`, `useSetNotificationSettings`, `useTestNotification` |
| `src/components/mail/mail-context.tsx` | `selectedMessageId` |
| `src/components/mail/inbox.tsx` | استخدام السياق بدل الحالة المحلية |
| `src/components/mail/mail-shell.tsx` | الجرس والنافذة |
| `src/routes/settings.tsx` | الإعدادات الحقيقية |
| `src/routes/accounts.tsx` | حذف المفتاح الشكلي |
| `src/styles.css` | شارة رقمية، أقسام، وسم Spam، إظهار الجرس ≤900px |

---

## 8. التوثيق

| الملف | ما يُضاف |
|---|---|
| `README.md` §4.8 | جرس الإشعارات: Inbox + Spam، العدد، فتح الرسالة، تعليم الكل كمقروء |
| `README.md` §4.10 | إعدادات الإشعارات الحقيقية وزر الاختبار |
| `README.md` §5.2 | أوامر `notification_settings`, `set_notification_settings`, `test_notification` |
| `README.md` §6 | مخطط v12 وجدول `notified_messages` |
| `README.md` §11 | قيود: التوست في التطوير باسم PowerShell، لا فتح رسالة من التوست، لا مزامنة خلفية |
| `README.md` §14 | مدخل تغيير كامل |
| `AGENTS.md` | قاعدة: الإشعارات تُقرأ من SQLite، الجدول المستقل، baseline، لا فشل مزامنة بسبب إشعار |
| `docs/bill.md` | هذه الخطة |
| `docs/gimallayout.md` | لا تغيير |

---

## 9. الاختبارات

### Rust (وحدة)

`notify.rs`:
1. رسالة واحدة → عنوان/نص صحيحان.
2. ثلاث رسائل → تجميع وعدّ صحيح.
3. `preview = false` → لا أسماء ولا مواضيع.
4. قصّ طويل لا يقطع حرفاً عربياً أو إيموجي.
5. Inbox + Spam في نفس الدفعة → توستان لا أكثر.
6. مجلد غير مدعوم → لا شيء.

`db/mod.rs`:
7. `mark_notified` ثم `unnotified_messages` → فارغ.
8. `mark_notified` مرتين → لا خطأ ولا تكرار.
9. `prune_notified` يحذف القديم فقط.
10. الترقية v11 → v12 تُسجّل كل الصفوف.

### Frontend

`src/test/notifications.test.ts`:
11. تقسيم `alerts` إلى Inbox/Spam وعدّ صحيح.
12. `sidebarFolderName` لكل القيم المعروفة والمجهولة.

### يدوي (أنت)

13. `npm run tauri dev` → افتح حساباً، أرسل رسالة لنفسك، حدّث Inbox → توست (باسم PowerShell).
14. أرسل إلى Spam أو علّم رسالة كـ Spam → توست Spam.
15. اضغط الصف في الجرس → تُفتح الرسالة في Spam.
16. `Mark all as read` → تختفي الشارة.
17. أغلق التطبيق وأعد فتحه → الإعدادات محفوظة.
18. `npm run tauri build` ثم تثبيت → اسم وأيقونة MailFlow في التوست.

---

## 10. المخاطر والحدود

| الخطر | الأثر | التخفيف |
|---|---|---|
| توست التطوير باسم PowerShell | يبدو غير احترافي أثناء التطوير | موثّق؛ الشكل النهائي بعد التثبيت |
| لا فتح رسالة من التوست | المستخدم يبحث عنها | الجرس يعرض Inbox + Spam، والضغط يفتحها |
| لا مزامنة خلفية | لا إشعار أثناء الخمول | موثّق كعمل لاحق؛ الإشعار عند المزامنة |
| Focus Assist يكتم التوست | يبدو معطلاً | ملاحظة في الإعدادات |
| 3 توستات كحد ويندوز | فقدان إشعارات | إشعاران كحد أقصى |
| رسالة تنتقل Inbox ↔ Spam | إشعار مكرر | `notified_messages` يمنع |
| `INSERT OR REPLACE` | فقدان حالة على الصف | جدول مستقل |
| حذف قاعدة البيانات | إشعارات قديمة | baseline عند أول مزامنة |
| خصوصية | ظهور المرسل والموضوع | مفتاح preview، ولا نص رسالة أبداً |

---

## 11. ترتيب التنفيذ والتحقق

1. **v12 + جدول `notified_messages`** → `cargo test` + اختبار الترقية.
2. **`notify.rs` + اختباراته** → `cargo test`.
3. **تسجيل الإضافة + تمرير `AppHandle` + ربط المزامنة** → `cargo check`.
4. **أوامر الإعدادات + DTO** → `cargo check` + `npm run typecheck`.
5. **خدمات TS + hooks** → `npm run typecheck`.
6. **صفحة الإعدادات + زر الاختبار** → فحص بصري.
7. **نقل `selectedId` إلى السياق** → التأكد من single/split وEscape.
8. **الجرس الجديد + CSS** → فحص 900px.
9. **التوثيق**.
10. **`npm run lint` + `npm test` + `npm run build` + `cargo test`**.

لا أشغّل التطبيق؛ التجربة اليدوية لك عبر `npm run tauri dev`.

---

## 12. معايير القبول النهائية

- الجرس يعرض عدداً حقيقياً لغير المقروء في Inbox وSpam.
- كل صف في الجرس يفتح رسالته في مجلدها.
- إشعارات ويندوز تصل لرسائل Inbox وSpam الجديدة، مرة واحدة لكل رسالة.
- الإعدادات تُحفظ وتؤثر فعلاً، ولا مفتاح بلا وظيفة.
- زر الاختبار يثبت أن النظام يستقبل الإشعارات.
- لا انفجار إشعارات عند إضافة حساب أو ترقية قاعدة بيانات.
- لا فشل مزامنة بسبب الإشعار.
- التوثيق محدّث، والفحوص خضراء.
