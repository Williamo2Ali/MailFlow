# سجل تنفيذ خطة الجرس والإشعارات — MailFlow

> **الملف الأصلي:** `plans/BELL_NOTIFICATIONS_PLAN.md`
> **هذا الملف:** سجل لما نُفِّذ فعلاً، خطوة بخطوة، مع الفحوص والانحرافات عن الخطة.
> **آخر تحديث:** 2026-11-30
> **الحالة العامة:** المراحل 0–5 مكتملة (بموافقة المستخدم على المرحلة 4).

---

## جدول الحالة

| المرحلة | الوصف | الحالة |
|---|---|---|
| 0 | خط الأساس (فحوص بلا تعديل) | ✅ مكتملة |
| 1 | الجرس المفيد (React فقط) | ✅ مكتملة |
| 2 | الإعدادات الحقيقية + الإضافة + زر الاختبار | ✅ مكتملة |
| 3 | إشعارات المزامنة (v12 + Spam المرافقة) | ✅ مكتملة |
| 4 | مزامنة خلفية (اختيارية) | ✅ مكتملة بموافقة |
| 5 | التوثيق والفحص النهائي | ✅ مكتملة |

---

## المرحلة 0 — خط الأساس

### ما نُفِّذ

- [x] `rustc --version` → `1.99.1` (المطلوب ≥ 1.90) ✅
- [x] `cargo check --manifest-path src-tauri/Cargo.toml` → ناجح
- [x] `cargo test --manifest-path src-tauri/Cargo.toml` → **فشل بيئي** (`os error 1455: paging file is too small`)، وليس خطأ كود
- [x] `npm run typecheck` → ناجح
- [x] `npm run lint` → 0 أخطاء، 8 تحذيرات `react-refresh` قديمة
- [x] `npm test` → ناجح: 6 ملفات / 51 اختباراً
- [x] فحص وجود `src/test/setup.ts` واختبارات الواجهة

### نتائج مهمة

1. **الخطة كانت مخطئة في §2:** مجلد `src/test` موجود، و`setup.ts` موجود، وهناك 6 ملفات اختبار واجهة. لذلك **لم يُنشأ** `src/test/setup.ts` في المرحلة 1.
2. **`cargo test`:** الفشل سببه ضغط الذاكرة (ذاكرة حرة 4.2 GB من 15.6، وملف ترحيل 4 GB) مع `jobs = 4`.
   - لاحقاً في المرحلة 2 نجح `cargo test --lib` باستخدام `CARGO_BUILD_JOBS=1` (83 اختباراً). أي أن اختبارات Rust ممكنة على هذا الجهاز بمهمة واحدة.
3. أول تشغيل لـ `npm test` سقط فيه worker واحد (`Worker exited unexpectedly`) مع نجاح 31 اختباراً؛ إعادة التشغيل نجحت مرتين متتاليتين. رُجِّح أنه أثر ضغط الذاكرة نفسه.

### تعديلات على الملفات

لا شيء. (حُذفت سجلات الفحص المؤقتة التي أُنشئت أثناء التشخيص.)

---

## المرحلة 1 — الجرس المفيد (React فقط)

### 1.1 `src/components/mail/mail-context.tsx`

- [x] أُضيف إلى `MailContextValue`:
  ```ts
  selectedMessageId: string | null;
  setSelectedMessageId: Dispatch<SetStateAction<string | null>>;
  ```
- [x] أُضيف `useState<string | null>(null)` داخل `MailProvider`.
- [x] أُضيفت القيمتان إلى `value` الخاص بالمزوّد.

**انحراف مقصود:** نوع المُحدِّث `Dispatch<SetStateAction<...>>` بدل `(value) => void` في الخطة، لأن `inbox.tsx` يستخدم التحديثات الوظيفية `setSelectedId((current) => ...)` في 4 مواضع؛ النوع الأبسط كان سيكسر `tsc`.

### 1.2 `src/components/mail/inbox.tsx`

- [x] حُذفت الحالة المحلية `const [selectedId, setSelectedId] = useState<string | null>(null)`.
- [x] صار الاختيار يأتي من `useMail()` بالاسم المستعار نفسه:
  ```ts
  selectedMessageId: selectedId,
  setSelectedMessageId: setSelectedId,
  ```
  فلم تتغير بقية المواضع (~20 موضعاً).
- [x] أُضيف `setSelectedId` إلى اعتماديات `closeMessage` (تحذير `exhaustive-deps` فقط، بلا تغيير سلوك).
- [x] `mobile-reading` صار يُفعَّل أيضاً عند وجود رسالة محددة:
  ```tsx
  className={`inbox-layout${mobileReading || selected ? " mobile-reading" : ""}...`}
  ```
  **السبب:** عند ≤900px كان القارئ يظهر فقط بعد نقرة صف (`setMobileReading(true)`)، وفتح رسالة من الجرس لم يكن ليُظهرها على نافذة ضيقة.

**لم يتغير:** Next/Previous، `closeMessage`، Escape، ووضع single-pane.

### 1.3 `src/components/mail/notification-utils.ts` (جديد)

- [x] `splitAlerts(messages)` → `{ inbox, spam, all }` لغير المقروء فقط في `inbox` و`spam`، و`all` = Inbox ثم Spam.
- [x] `sidebarFolderName(folder)` → أسماء المجلدات المعروفة (`inbox` → `Inbox` …)، والمجهول → `"Inbox"`.

### 1.4 `src/components/mail/mail-shell.tsx`

- [x] المصدر: `splitAlerts(messages)` بدل `unreadInbox`.
- [x] عدّاد الشريط الجانبي لـ Inbox بقي **Inbox فقط** (`unreadInboxTotal`).
- [x] `alertTotal` للجرس = Inbox + Spam.
- [x] الزر: `aria-label` مفصّل `"5 unread messages — 3 in Inbox, 2 in Spam"` أو `"Notifications"`.
- [x] شارة رقمية `<span className="notification-count">` بدل النقطة، مع `99+` فوق 99.
- [x] النافذة:
  - الوصف: `"5 unread — 3 in Inbox, 2 in Spam"` أو `"You’re up to date."`
  - قسمان: Inbox ثم Spam، بحد 4 صفوف لكل قسم.
  - رأس كل قسم يعرض اسمه وعدّاده.
  - وسم `Spam` على صفوف Spam.
  - القسم الفارغ يعرض `"Nothing unread in Inbox."` / `"Nothing unread in Spam."`
  - عند صفر رسائل تظهر الرسالة القديمة `"No new messages. Enjoy the quiet."` بدل قسمين فارغين.
- [x] `noticeRow()` مساعد واحد يرسم الصف، بدل تكرار JSX.
- [x] الضغط على صف:
  ```ts
  function openNotification(message: MailMessage) {
    setAccount(message.accountId);
    selectFolder(sidebarFolderName(message.folder));
    setSelectedMessageId(message.id);
    setNotificationsOpen(false);
    if (path !== "/") void navigate({ to: "/" });
  }
  ```
- [x] تنظيف الاختيار عند مغادرة المسار `/` (لا عند unmount):
  ```ts
  useEffect(() => {
    if (path !== "/") setSelectedMessageId(null);
  }, [path, setSelectedMessageId]);
  ```
  أثر جانبي مستقل عن `selectedMessageId`، فلا يمسح رسالة فُتحت من الجرس أثناء الانتقال إلى `/`.
- [x] زر **Mark all as read**: ينفّذ `useMessageAction().mutate({ messageIds: alerts.map(...), action: "read" })` ثم يغلق النافذة، ويُعطَّل أثناء الطلب.
- [x] زر **Open inbox** بقي كما هو، والزرّان داخل `.notice-actions`.

### 1.5 `src/styles.css`

- [x] حُذف `.notification-button.has-unread::after` (النقطة).
- [x] أُضيف `.notification-count`: شارة 15px مستديرة بلون `--primary`، بحدّين بلون الخلفية، و`pointer-events: none`.
- [x] أُضيف `.notice-section`, `.notice-section + .notice-section` (فاصل علوي), `.notice-section-head`, `.notice-tag` (لون `--warning`), `.notice-actions`.
- [x] `.notice-time` صار `display:flex` ليتسع لوسم Spam.
- [x] حُذفت قاعدة إخفاء الجرس عند ≤900px:
  `.header-actions > .notification-button { display: none }`
  (زر Compose يصبح أيقونة 34px هناك، والمساحة تتسع).

### 1.6 الاختبارات

- [x] `src/components/mail/notification-utils.test.ts` (جديد) — 6 اختبارات:
  - تقسيم Inbox/Spam والعدّ
  - تجاهل المقروء والمجلدات الأخرى
  - ترتيب Inbox قبل Spam في `all`
  - القوائم الفارغة
  - `sidebarFolderName` للمعروف
  - `sidebarFolderName` للمجهول → `"Inbox"`

### 1.7 الفحوص

- [x] `npm run typecheck` ✅
- [x] `npm run lint` ✅ 0 أخطاء، 8 تحذيرات قديمة
- [x] `npm test` ✅ 7 ملفات / 57 اختباراً (كان 51)
- [x] `npm run build` ✅

### 1.8 غير مُتحقَّق آلياً (يحتاج تجربة يدوية)

- [ ] فتح رسالة Spam من الجرس يفتح مجلد Spam مع الرسالة نفسها
- [ ] `Mark all as read` على القسمين
- [ ] ظهور الجرس عند ≤900px
- [ ] Escape / X في وضع single، وعدم إعادة فتح رسالة قديمة بعد زيارة صفحة أخرى
- [ ] ملاحظة: رسائل Spam **الجديدة** لا تصل حتى تُزامَن (المرحلة 3)

---

## المرحلة 2 — الإعدادات الحقيقية + الإضافة + زر الاختبار

### 2.1 الإضافة (`Cargo.toml` + `lib.rs`)

- [x] `tauri-plugin-notification = "2"` في `[dependencies]` (جُرِّب `2.8.1`).
- [x] `.plugin(tauri_plugin_notification::init())` بعد `window-state`.
- [x] **لم يُضف** `mod notify;` (مؤجّل للمرحلة 3).
- [x] لا صلاحية جديدة في `capabilities/default.json` (الاستدعاء من Rust).

### 2.2 `src-tauri/src/models.rs`

- [x] `NotificationSettings`:
  ```rust
  pub struct NotificationSettings {
      pub desktop: bool,
      pub preview: bool,
      /// "inbox_spam" | "inbox" | "spam"
      pub scope: String,
  }
  ```
  مع `camelCase` و`Serialize`/`Deserialize`.

### 2.3 `src-tauri/src/db/mod.rs`

- [x] `notification_settings()`:
  - `desktop`/`preview`: أي قيمة غير `"0"` = مفعّل (والغياب = مفعّل).
  - `scope`: `"inbox"` أو `"spam"` وإلا `"inbox_spam"`.
- [x] `set_notification_settings()`:
  - يرفض `scope` خارج القيم الثلاث بـ `AppError::InvalidData` **قبل** أي كتابة.
  - يكتب المفاتيح الثلاثة عبر `set_setting`.
- [x] 4 اختبارات جديدة:
  - `notification_settings_start_at_the_documented_defaults`
  - `notification_settings_round_trip`
  - `notification_settings_reject_an_unknown_scope` (ويتحقق أن المخزّن لم يتغير)
  - `notification_settings_ignore_a_stored_value_they_do_not_know`

### 2.4 `src-tauri/src/commands.rs` + `lib.rs`

- [x] `notification_settings(database)` → `NotificationSettings`
- [x] `set_notification_settings(database, settings)` → `()`
- [x] `test_notification(app)`:
  ```rust
  app.notification().builder()
     .title("MailFlow — test notification")
     .body("Windows delivered this test. New mail will look like this.")
     .show()
  ```
  يتجاهل المفاتيح، ويحوّل الخطأ إلى `AppError::State` (هنا فقط يُعرض للمستخدم).
- [x] الأوامر الثلاثة مسجّلة في `generate_handler!`.

### 2.5 الطبقة الأمامية

- [x] `src/types/domain.ts`:
  ```ts
  export type NotificationScope = "inbox_spam" | "inbox" | "spam";
  export type NotificationSettings = { desktop: boolean; preview: boolean; scope: NotificationScope };
  ```
- [x] `src/services/contracts.ts`: `getNotificationSettings`, `setNotificationSettings`, `testNotification`.
- [x] `src/services/tauri-service.ts`: `invoke` لكل أمر.
- [x] `src/services/mock-service.ts`: كائن في الذاكرة بالافتراضيات (`true/true/inbox_spam`)، و`testNotification` لا تفعل شيئاً في المتصفح.
- [x] `src/hooks/use-mail-data.ts`:
  - `useNotificationSettings()` → `queryKey: ["notification-settings"]`
  - `useSetNotificationSettings()` → `setQueryData` بعد النجاح
  - `useTestNotification()`

### 2.6 `src/routes/settings.tsx`

- [x] توسيع `SettingSelect` (اختياري، لا يكسر الاستخدامات الأخرى):
  - `value?: string`, `onChange?: (value: string) => void`, `disabled?: boolean`
  - خيارات `string | { value, label }`
  - `value` يُمرَّر فقط عند تمريره (يبقى غير متحكَّم به في بقية الأقسام).
- [x] قسم Notifications صار حقيقياً:
  | العنصر | النوع | الأثر |
  |---|---|---|
  | Desktop notifications | `Switch` متحكَّم به | `desktop` |
  | Show message previews | `Switch` | `preview` |
  | Notify me about | قائمة `Inbox and Spam` / `Inbox only` / `Spam only` | `scope` |
  | Send a test notification | `Button` | `test_notification` |
- [x] حُذفت: Notification sound، App badge، Do not disturb.
- [x] تُعطَّل العناصر أثناء `isLoading` أو الحفظ (`isPending`).
- [x] سطر توضيحي: «Windows controls the sound and Focus Assist for these notifications.» (`.settings-note`).
- [x] عرض خطأ التحميل وفشل الاختبار داخل `provider-error`.

### 2.7 `src/routes/accounts.tsx`

- [x] حُذف مفتاح الإشعارات الشكلي من بطاقة الحساب.
- [x] حُذف استيراد `Switch` غير المستخدم.

### 2.8 `src/styles.css`

- [x] `.settings-section > .settings-note` (سطر صغير تحت القسم).

### 2.9 الفحوص

- [x] `cargo check` ✅
- [x] `cargo test --lib` ✅ **83 اختباراً** (منها 4 جديدة)
  - استُخدم `CARGO_BUILD_JOBS=1` لتجنّب خطأ ملف الترحيل (`os error 1455`).
  - لا توجد `tests/` تكامل ولا `[[bin]]`، فـ`--lib` يغطي كل اختبارات Rust.
- [x] `npm run typecheck` ✅
- [x] `npm run lint` ✅ 0 أخطاء، 8 تحذيرات قديمة
- [x] `npm test` ✅ 7 ملفات / 57 اختباراً
- [x] `npm run build` ✅

### 2.10 غير مُتحقَّق آلياً (يحتاج تجربة يدوية)

- [ ] بقاء القيم بعد إعادة تشغيل التطبيق
- [ ] ظهور توست عند **Send test**
  - في وضع التطوير سيظهر باسم **PowerShell**؛ الاسم والأيقونة الصحيحان بعد `npm run tauri build` والتثبيت
- [ ] لا مفتاح ظاهر بلا أثر في قسم Notifications

---

## المرحلة 3 — إشعارات المزامنة (v12 + Spam المرافقة)

### 3.1 قاعدة البيانات — الإصدار 12 (`src-tauri/src/db/migrations.rs`)

- [x] `const SCHEMA_VERSION: i64 = 12;`
- [x] خطوة v11 تكتب الرقم الحرفي `11`، وأُضيف `current = 11;` بعد `commit()`.
- [x] `SCHEMA_V12`:
  - جدول `notified_messages(message_id PK, account_id, notified_at)` بلا مفتاح أجنبي.
  - فهرس `idx_notified_account`.
  - خط الأساس: `INSERT OR IGNORE ... SELECT id, account_id, datetime('now') FROM messages;`
- [x] خطوة `if current < 12` تكتب `SCHEMA_VERSION`.

### 3.2 دوال `db/mod.rs`

- [x] `unnotified_messages(&self, ids: &[String]) -> Result<Vec<String>, AppError>`
  - دفعات من 500 معرّف، وتحافظ على ترتيب المُدخل.
- [x] `mark_notified(&self, account_id: &str, ids: &[String]) -> Result<(), AppError>`
  - `INSERT OR IGNORE` داخل معاملة واحدة، والطابع الزمني `Local::now().to_rfc3339()`.
- [x] `prune_notified(&self, days: i64) -> Result<(), AppError>`
  - يحذف الأقدم فقط بمقارنة `julianday` (تتعامل مع صيغتَي التاريخ معاً).
- [x] **انحراف عن الخطة:** `mark_notified` يأخذ `account_id`، لأن العمود `account_id` في الجدول `NOT NULL` ولا يمكن استنتاجه من المعرّف وحده.
- [x] 3 اختبارات جديدة: `mark_notified_removes_the_ids_from_the_unnotified_list`، `mark_notified_is_idempotent`، `prune_notified_only_drops_old_rows`.

### 3.3 `SyncReport` في `sync.rs`

- [x] `pub struct SyncReport { first_sync: bool, unread: Vec<UnreadMail> }` مع `Default`.
- [x] `pub struct UnreadMail { provider_id, sender, subject }` مع `Clone`.
- [x] `sync_account` و`sync_inner` تعيدان `Result<SyncReport, AppError>`.
- [x] مسارات التخطي (مزوّد غير مدعوم، مزامنة جارية، مجلد غير مدعوم، throttle) تعيد `SyncReport::default()`.
- [x] `first_sync = database.last_sync(...).is_none()` يُقرأ **قبل** `replace_folder`.
- [x] `unread` يُبنى من `page.messages` بعد نجاح `replace_folder`.
- [x] `load_more` بلا تغيير ولا إشعار.
- [x] `save_draft` ما زال `let _ = sync_account(...)` بلا إشعار.

### 3.4 `src-tauri/src/notify.rs` (جديد) + `mod notify;` في `lib.rs`

- [x] `NewMail`, `Toast`, `plan_toasts(mail, preview)`.
- [x] التجميع حسب المجلد، توست واحد لكل مجلد، Inbox ثم Spam (حد أقصى اثنان).
  - رسالة واحدة: `Inbox — new message` / `Spam — new message`.
  - عدة رسائل: `Inbox — 3 new messages`.
- [x] `preview=true`: `Sender: Subject`، وعند التعدد `Sender1, Sender2 +N more`.
- [x] `preview=false`: `1 new message` أو `N new messages` بلا أسماء ولا مواضيع.
- [x] القصّ على حدود الأحرف (`chars()`): الموضوع 80 حرفاً والمرسل 40، مع `…` عند القصّ.
- [x] `notify_new_mail(app, database, account_id, folder, report)`:
  1. يخرج لأي مجلد غير `inbox`/`spam`.
  2. يقرأ `NotificationSettings`.
  3. المرشّحون من `report.unread` (مجلدات التنبيه فقط).
  4. المعرّفات = `"<account_id>:<provider_id>"`.
  5. `unnotified_messages` ثم `mark_notified` **دائماً** حتى مع التعطيل أو خط الأساس.
  6. إن كان `first_sync` أو `!desktop` أو لا جديد → خروج.
  7. فلترة `scope` ثم عرض التوستات بـ`let _ = ...show()`.
  8. `prune_notified(90)`.
- [x] **انحراف مقصود:** يُسجَّل كل غير مقروء في Inbox/Spam حتى لو منعه `scope`، ثم يفلتر `scope` العرض فقط. السبب: منع انفجار إشعارات عند تغيير النطاق لاحقاً (نفس مبدأ تعطيل الإشعارات).
- [x] **انحراف صغير:** `prune_notified` يُستدعى بعد التسجيل مباشرة، لا فقط عند عرض توست، حتى لا يتراكم الجدول لمن يُبقي الإشعارات معطّلة.
- [x] 7 اختبارات: رسالة واحدة، التجميع والعدّ، `preview=false`، القصّ العربي/الإيموجي، Inbox+Spam = توستان، مجلدات غير مدعومة، `scope_allows`.

### 3.5 الربط في `commands.rs`

- [x] `list_messages` صارت تأخذ `app: tauri::AppHandle` وتستدعي `notify_new_mail` لكل مزامنة ناجحة.
- [x] مزامنة Spam المرافقة بعد Inbox (best-effort، خاضعة للـ throttle)، وإشعارها أيضاً.
- [x] فشل المزامنة أو الإشعار لا يظهر كخطأ للمستخدم (`if let Ok(report)` و`let _ =`).

### 3.6 الفحوص

- [x] `cargo check` ✅
- [x] `cargo test --lib` ✅ **95 اختباراً** (كان 83؛ +12)
  - استُخدم `CARGO_BUILD_JOBS=1` كما في المرحلة 2.
- [x] لم تتغير ملفات الواجهة، فلم تُعَد فحوص npm في هذه المرحلة (تُعاد في المرحلة 5).

### 3.7 غير مُتحقَّق آلياً (يحتاج تجربة يدوية)

- [ ] رسالة جديدة غير مقروءة في Inbox → توست واحد؛ وفي Spam → توست Spam.
- [ ] إعادة المزامنة لا تكرر الإشعار.
- [ ] أول مزامنة لحساب جديد، لكل من Inbox وSpam، لا تُنتج توستاً.
- [ ] الترقية من v11 لا تُشعر ببريد قديم.
- [ ] تعطيل `Desktop notifications` يوقف العرض، وتفعيله لاحقاً لا يُشعر بالقديم.
- [ ] `Inbox only` يمنع Spam، و`Spam only` يمنع Inbox.
- [ ] فشل الإشعار لا يظهر كخطأ مزامنة.
- [ ] رسائل Spam تظهر في الجرس بعد مزامنة Inbox.

---

## المرحلة 4 — المزامنة الخلفية (بموافقة المستخدم)

### 4.1 `src-tauri/src/background.rs` (جديد)

- [x] `spawn(app)` من `setup` بعد إدارة الحالة، عبر `tauri::async_runtime::spawn`.
- [x] `tokio::time::interval` بفاصل **5 دقائق** (ميزة `time` مفعّلة)، مع تخطّي أول نبضة حتى لا يتأخر بدء التطبيق.
- [x] الجولة تعمل فقط إذا كان `notify.desktop` **و**`notify.background` مفعّلين.
- [x] لكل حساب حقيقي غير `needs_reconnect`: مزامنة `inbox` ثم `spam` عبر المسار المشترك، فيسري عليها الـ throttle وحارس `begin_sync`.
- [x] بعد كل جولة يُصدر `mailflow://synced`، حتى مع جولة فارغة (قد تُقرأ رسالة أو تُحذف من جهاز آخر).
- [x] `mod background;` في `lib.rs`.

### 4.2 المسار المشترك `notify::sync_and_notify`

- [x] دالة واحدة للمزامنة + الإشعار، تستخدمها `commands::list_messages` و`background.rs`، فلا يختلف السلوك بين المسارين.
- [x] فشل المزامنة أو التوست يُبتلع هنا (المزامنة سجّلت خطأها بنفسها).

### 4.3 الإعدادات (`notify.background`)

- [x] `models.rs`: العمود `background` في `NotificationSettings`.
- [x] `db`: قراءة `notify.background` (الغياب أو أي قيمة غير `"0"` = مفعّل)، وكتابتها في `set_notification_settings`.
- [x] الافتراضي **مفعّل**، لأن الخطة تقول «قابل للإيقاف بمفتاح»؛ وإيقافه يوقف الجولات فوراً.
- [x] اختبارات الإعدادات حُدِّثت لتشمل `background` (الافتراضيات والذهاب والعودة).

### 4.4 الواجهة

- [x] `domain.ts`: `background: boolean` في `NotificationSettings`.
- [x] `mock-service.ts`: الافتراضي `background: true`.
- [x] `settings.tsx`: مفتاح **Check for new mail in the background** مع شرح أنه يعمل كل خمس دقائق ويحتاج الإشعارات مفعّلة.
- [x] `use-mail-data.ts`: `useMailSyncedEvents()` يستمع لـ`mailflow://synced` ويُبطل `["messages"]` و`["accounts"]`، مع تنظيف المستمع.
- [x] `mail-shell.tsx`: يُثبَّت المستمع مرة واحدة في `Shell` بجانب `useArchiveEvents`.
- [x] **انحراف صغير:** الاستماع في هوك React (`use-mail-data.ts`) لا داخل كائن `src/services`، لأن الخدمات دوال طلب فقط ولا تملك دورة حياة. نفس النمط المستخدم في `useArchiveEvents`.

### 4.5 الفحوص

- [x] `cargo check` ✅
- [x] `cargo test --lib` ✅ **95 اختباراً**
- [x] `npm run typecheck` ✅
- [x] `npm run lint` ✅ 0 أخطاء، 8 تحذيرات قديمة
- [x] `npm test` ✅ 7 ملفات / 57 اختباراً

### 4.6 غير مُتحقَّق آلياً (يحتاج تجربة يدوية)

- [ ] وصول رسالة أثناء الخمول وخلال ≤5 دقائق يظهر توست.
- [ ] إيقاف `Check for new mail in the background` يوقف الجولات.
- [ ] إيقاف `Desktop notifications` يوقف الجولات أيضاً.
- [ ] تحديث الجرس والقائمة تلقائياً دون نقرة بعد `mailflow://synced`.
- [ ] لا مزامنتان متداخلتان عند استخدام التطبيق أثناء الجولة.

---

## المرحلة 5 — التوثيق والفحص النهائي

### 5.1 `README.md`

- [x] §2: `notify.rs` و`background.rs` في خريطة الطبقة الأصلية، وv1 → v12.
- [x] §4.8: الجرس Inbox + Spam، العدد، الأقسام، فتح الرسالة، Mark all as read، Toast المجمّع.
- [x] §4.10: قسم Notifications الحقيقي (المفاتيح والنطاق والخلفية وزر الاختبار) وإزالة «notification switches» من الشكلية.
- [x] §5.2: أوامر `notification_settings` و`set_notification_settings` و`test_notification`، وتحديث ملاحظة `list_messages`.
- [x] §6: العنوان v12، صف `notified_messages`، وقاعدة v12.
- [x] §8.2: مزامنة Spam المرافقة وحلقة الخلفية والحدث.
- [x] §11: أعراض التوست (اسم PowerShell في التطوير، Focus Assist، التأخر حتى 5 دقائق)، وتحديث قائمة غير المنفَّذ.
- [x] §12: تحديث عنصر «Settings wiring».
- [x] §14: مدخل تغيير بتاريخ 2026-11-30.

### 5.2 `AGENTS.md`

- [x] قسم **Notifications and background refresh**: الإعدادات في SQLite، الجدول المستقل، خط الأساس لكل (حساب، مجلد)، `SyncReport`، المسار المشترك، Spam المرافقة، الحلقة والحدث، ولا فشل مزامنة بسبب إشعار.
- [x] تحديث سطر الجرس (Inbox + Spam ورقم).
- [x] تحديث الإصدار الحالي إلى 12 وتحذير خطوة v11.

### 5.3 `docs/bellplan.md`

- [x] نسخة الخطة في `docs/bellplan.md` مع سطر حالة يشير إلى سجل التنفيذ.

### 5.4 الفحص النهائي

- [x] `cargo check` ✅
- [x] `cargo test --lib` (`CARGO_BUILD_JOBS=1`) ✅ **95 اختباراً**
- [x] `npm run typecheck` ✅
- [x] `npm run lint` ✅ 0 أخطاء، 8 تحذيرات قديمة
- [x] `npm test` ✅ 7 ملفات / 57 اختباراً
- [x] `npm run build` ✅ (تحذير حجم حزمة 500 kB قديم)

---

## ملاحظات معمارية أُضيفت أثناء التنفيذ (للمرحلة 3 وما بعدها)

1. **`cargo test` على هذا الجهاز:** استخدم `CARGO_BUILD_JOBS=1`. الافتراضي (`jobs = 4`) يستهلك الذاكرة/ملف الترحيل ويفشل بـ `os error 1455`.
2. **ترحيل v11 (أُصلح في المرحلة 3):** كان يكتب `SCHEMA_VERSION`؛ صار يكتب `11` حرفياً ويضبط `current = 11`، وإلا فإن أي قاعدة جديدة (تثبيت نظيف) كانت ستكتب 12 في v11 وتتخطى v12.
3. **اختيار الرسالة في السياق:** يُنظَّف عند مغادرة `/` لا عند unmount، لتجنّب تشغيل StrictMode المزدوج.
4. **الإشعار لا يدخل `sync.rs`:** يبقى `SyncReport` نقيّاً، ويُستدعى الإشعار من `notify::sync_and_notify` (المستخدمة في `list_messages` وحلقة الخلفية).
5. **Spam المرافقة:** `list_messages` تزامن Spam بعد Inbox (best-effort، خاضعة للـ throttle) منذ المرحلة 3، ويُشعَر بها بنفس مسار Inbox.
6. **الإعدادات في SQLite:** الواجهة تقرأها من Rust فقط؛ تغييرها لا يتم في `localStorage`.
7. **الحلقة الخلفية اختيارية:** تعمل فقط مع `notify.desktop` و`notify.background`، ولا تجلب شيئاً والتطبيق مغلق. الحدث `mailflow://synced` يحمل بلا بيانات ويُبطل الكاش.

---

## قائمة تحقق نهائية

- [x] الجرس: Inbox + Spam، برقم، وكل صف يفتح رسالته في مجلدها.
- [x] Mark all as read على القسمين، والجرس ظاهر عند ≤900px.
- [x] الإعدادات في SQLite (desktop/preview/scope/background) مع زر اختبار.
- [x] توست واحد لكل مجلد، مرة واحدة لكل رسالة، بلا نص رسالة.
- [x] خط أساس لكل (حساب، مجلد)، وترقية v11 لا تُشعر بالقديم.
- [x] لا فشل مزامنة بسبب إشعار، وSpam يُزامَن مرافقاً لـ Inbox.
- [x] مزامنة خلفية كل 5 دقائق بحدث تحديث، ومفتاح لإيقافها.
- [x] `README.md` و`AGENTS.md` و`docs/bellplan.md` محدّثة.
- [x] `cargo check`, `cargo test --lib`, `npm run typecheck`, `npm run lint`, `npm test`, `npm run build` كلها ناجحة.
- [ ] التجارب اليدوية في §3.7 و§4.6 تبقى على المستخدم عبر `npm run tauri dev`.
