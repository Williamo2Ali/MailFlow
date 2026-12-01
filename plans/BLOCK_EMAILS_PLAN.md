# خطة ميزة حظر المرسل (Block sender / Block email) — MailFlow

> **الحالة:** خطة للتنفيذ، لم يُعدَّل أي كود بعد.
> **النطاق:** حظر مرسل أو نطاق داخل MailFlow، ونقل رسائله إلى Spam عند المزوّد، وعرضها في قسم **Blocked** بدل Spam.
> **التاريخ:** 2026-12-01
> **الأساس:** قراءة `commands.rs` و`db/mod.rs` و`db/migrations.rs` و`sync.rs` و`notify.rs` و`inbox.tsx` و`row-actions.ts` و`sender-group.tsx` و`mail-shell.tsx` و`notification-utils.ts` و`contracts.ts`. **لم أشغّل التطبيق**؛ الأرقام تقديرية (±20 سطرًا) والمصدر هو الكود.

---

## 0. قواعد العمل للوكيل

1. نفّذ **مرحلة واحدة فقط** ثم اكتب تقريرًا قصيرًا (ما تغيّر، ما نجح، ما فشل) و**توقّف** حتى يقول المستخدم «التالي».
2. اقرأ `AGENTS.md` قبل التعديل؛ أولويته على هذه الخطة عند التعارض.
3. **لا صلاحيات OAuth جديدة، ولا إعادة ربط لأي حساب.** كل شيء يعمل بـ `gmail.modify` و`Mail.ReadWrite` الحاليتين.
4. **لا تعدّل** منطق الإرسال ولا المسودات ولا المرفقات ولا المعاينة ولا الأرشفة المحلية.
5. لا تُنشئ جدولًا أو عمودًا جديدًا بعد v13 في هذه الميزة؛ كل ما تحتاجه موجود في الخطوة الأولى.
6. منطق المطابقة والتحقق **خالص** في ملفات مستقلة قابلة للاختبار (Rust + TS)، والواجهة لا تعيد كتابته.
7. لا تشغّل `npm run tauri dev`؛ التجربة اليدوية للمستخدم.
8. عند أي غموض في نص الواجهة أو السلوك: اسأل، لا تختر من عندك.

---

## 1. الهدف

1. زر **Block sender** في: لوحة القراءة، شريط إجراءات الصف (hover)، قائمة مجموعة المرسل.
2. زر **Block email** لإدخال عنوان أو نطاق يدويًا وحظره.
3. الحظر يشمل **العنوان الدقيق والنطاق كاملًا معًا** في ضغطة واحدة (Checkbox‑ين، مُحدَّدان افتراضيًا، ويمكن إلغاء أحدهما).
4. عند الحظر: رسائل المرسل الموجودة **تُنقل إلى Spam عند المزوّد** (Gmail/Outlook)، والرسائل الجديدة **تُسحب تلقائيًا إلى Spam أثناء المزامنة**.
5. رسائل المرسل المحظور **لا تظهر في Spam داخل MailFlow**، بل في قسم جديد اسمه **Blocked**.
6. القاعدة **لكل حساب على حدة**، وتُحذف تلقائيًا مع حذف الحساب.
7. إلغاء الحظر متاح من الرسالة، ومن قسم Blocked، ومن نافذة الإدارة.

### خارج النطاق (صراحةً، لا تنفّذها)

- **فلاتر Gmail أو قواعد Outlook عند المزوّد** (`gmail.settings.basic` / `MailboxSettings.ReadWrite`): تتطلب صلاحيات جديدة وإعادة ربط كل حساب. مرفوضة بقرار المستخدم.
- قائمة الحظر الخاصة بـ Gmail: **غير مكشوفة لأي API**، ولا يمكن لتطبيق خارجي الكتابة فيها.
- إعادة الرسائل من Spam إلى Inbox عند إلغاء الحظر.
- حظر على مستوى الجهاز/التطبيق مشترك بين الحسابات.
- كشف/تشفير أو مزامنة قواعد الحظر بين الأجهزة.

---

## 2. النموذج المفاهيمي

**مصدر الحقيقة = جدول محلي في SQLite. المزوّد مجرّد مكان للرسائل.**

- `messages.folder` يبقى كما هو (`inbox`, `spam`, `trash`, …) لأنه يمثّل موقع الرسالة عند المزوّد.
- عمود جديد `messages.blocked` = **حالة مشتقة** تُحسب من `blocked_senders`، وليست قرارًا يدويًا لكل رسالة.
- لذلك:
  - إضافة قاعدة ⇒ `blocked = 1` لكل رسالة مطابقة في الحساب.
  - إزالة قاعدة ⇒ `blocked = 0` تلقائيًا بعد إعادة الحساب.
  - لا يوجد «حظر رسالة واحدة»؛ الحظر دائمًا على المرسل.

**استثناء مقصود عن قاعدة «المزوّد أولًا»:** قاعدة الحظر تُكتب محليًا أولًا، ثم يُنقل البريد إلى Spam عند المزوّد (best-effort). السبب: القاعدة المحلية هي المصدر الوحيد للحقيقة (لا يوجد مقابل عند المزوّد)، وفشل النقل لا يجوز أن يُفقد الحظر.

---

## 3. قاعدة البيانات — migration v13

في `src-tauri/src/db/migrations.rs`:

```sql
CREATE TABLE blocked_senders (
  id         TEXT PRIMARY KEY,              -- "<account_id>:<kind>:<pattern>"
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL CHECK (kind IN ('address','domain')),
  pattern    TEXT NOT NULL,                 -- lowercase؛ النطاق بدون @
  created_at TEXT NOT NULL,
  UNIQUE (account_id, kind, pattern)
);

ALTER TABLE messages ADD COLUMN blocked INTEGER NOT NULL DEFAULT 0;

CREATE INDEX idx_messages_account_blocked ON messages(account_id, blocked);
CREATE INDEX idx_messages_account_sender  ON messages(account_id, sender_addr);
```

قواعد إلزامية:

- `SCHEMA_VERSION` يصبح `13`.
- **اكتب الرقم `13` حرفيًا داخل خطوة v13**، لا `SCHEMA_VERSION` — نفس فخّ v11 الموثّق في `AGENTS.md` (الخطوة القديمة كانت تكتب الثابت فيتخطاها التثبيت النظيف).
- `replace_folder` يستخدم `INSERT OR REPLACE`، فهو **يصفّر `blocked`** لكل صف يُعاد كتابته. لذلك `apply_blocks` يجب أن يُستدعى **داخل نفس المعاملة بعد كل كتابة صفحة**، لا في النهاية فقط.
- `apply_action` لا يلمس `blocked`؛ لا تغيّر ذلك.

---

## 4. النواة (Rust)

### 4.1 `src-tauri/src/blocked.rs` (ملف جديد)

منطق خالص + اختبارات وحدة، بلا قاعدة بيانات وبلا HTTP:

```rust
pub enum BlockKind { Address, Domain }

pub struct Rule { pub kind: BlockKind, pub pattern: String }

/// "Name <a@b.com>" → "a@b.com" (lowercase, trimmed, بلا أقواس أو مسافات)
pub fn normalize_address(raw: &str) -> Option<String>;

/// "a@b.com" → "b.com"؛ None إن لم يوجد @
pub fn domain_of(address: &str) -> Option<&str>;

/// يرفض: فارغ، مسافات داخلية، `<>`، `"`, `,`, `;`, `\`، طول > 254،
/// نطاق بلا نقطة، أو عنوان بلا local part.
pub fn parse_address(raw: &str) -> Result<String, String>;

/// يقبل "@b.com" أو "b.com" → "b.com"
pub fn parse_domain(raw: &str) -> Result<String, String>;

pub fn sender_matches(address: &str, rules: &[Rule]) -> bool;

/// gmail.com, googlemail.com, outlook.com, hotmail.com, live.com, msn.com,
/// yahoo.com, icloud.com, me.com, proton.me, protonmail.com, aol.com, gmx.com
pub fn is_public_mail_domain(domain: &str) -> bool;
```

اختبارات إلزامية: مطابقة العنوان، مطابقة النطاق، **عدم** مطابقة `sub.example.com` عند حظر `example.com` (مطابقة النطاق تامّة بعد آخر `@`)، رفض النطاقات العامة، رفض `Name <a@b>` قبل التطبيع وقبوله بعده، رفض حظر بريد الحساب نفسه (يُفحص في الأمر لا هنا).

### 4.2 `src-tauri/src/db/mod.rs`

| الدالة | العمل |
|---|---|
| `apply_blocks(&self, account_id: &str) -> Result<()>` | استعلام واحد داخل معاملة: `UPDATE messages SET blocked = CASE WHEN EXISTS (SELECT 1 FROM blocked_senders b WHERE b.account_id = messages.account_id AND ((b.kind='address' AND lower(messages.sender_addr) = b.pattern) OR (b.kind='domain' AND lower(substr(messages.sender_addr, instr(messages.sender_addr,'@')+1)) = b.pattern))) THEN 1 ELSE 0 END WHERE account_id = ?1 AND folder NOT IN ('sent','drafts')` |
| `add_blocked_sender(&self, account_id, kind, pattern, now) -> Result<String>` | `INSERT OR IGNORE` ثم يُرجع `id`؛ يعيد استخدام الصف إن وُجد |
| `remove_blocked_sender(&self, id) -> Result<bool>` | حذف صف واحد |
| `list_blocked_senders(&self, account_id: Option<&str>) -> Result<Vec<BlockedSender>>` | مرتبة بـ `created_at DESC` |
| `blocked_inbox_ids(&self, account_id, limit) -> Result<Vec<String>>` | `SELECT id FROM messages WHERE account_id=?1 AND blocked=1 AND folder='inbox' LIMIT ?2` |
| `is_address_blocked(&self, account_id, address) -> Result<bool>` | للتحقق السريع في الواجهة (`Blocked` مقابل `Block`) |
| `list_messages` | أضف `blocked` إلى `SELECT` وإلى بناء `Mail` |
| `refresh_unread` | أضف `AND blocked = 0` إلى عدّادات `accounts.unread` و`mailboxes.unread` |

`apply_blocks` يُستدعى في:

- `replace_folder` — داخل المعاملة، بعد الإدراج وقبل `commit`.
- `append_folder` — نفس الشيء.
- `add_blocked_sender` / `remove_blocked_sender` — بعد الكتابة.

### 4.3 `src-tauri/src/models.rs`

```rust
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedSender {
    pub id: String,
    pub account_id: String,
    pub kind: String,      // "address" | "domain"
    pub pattern: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BlockResult {
    pub blocked: usize,  // رسائل صارت محظورة في الكاش
    pub moved: usize,    // نجح نقلها إلى Spam عند المزوّد
    pub failed: usize,   // فشل نقلها (تبقى مخفية محليًا)
}
```

و`Mail` يحصل على `pub blocked: bool`.

### 4.4 `src-tauri/src/commands.rs`

```rust
#[tauri::command]
pub async fn block_sender(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: String,
    address: String,
    block_address: bool,
    block_domain: bool,
) -> Result<BlockResult, AppError>
```

الخطوات بالترتيب:

1. `stored_account(&account_id)` — يرفض حسابات العينة `acc_*` (سلوك موجود).
2. `parse_address(&address)`؛ إن كان مساويًا لبريد الحساب ⇒ `AppError::InvalidData("You cannot block your own address.")`.
3. إن لم يُحدَّد أي خيار ⇒ خطأ.
4. `block_domain` و`is_public_mail_domain` ⇒ خطأ برسالة واضحة (حماية من حظر `gmail.com`).
5. إدخال القاعدة/القواعد محليًا (address ثم domain).
6. `apply_blocks(&account_id)` ثم `blocked_inbox_ids(&account_id, 20)`.
7. لكل id: `sync::access_token` مرة واحدة للحساب، ثم `mailbox::modify(... ["SPAM"], ["INBOX"])`، ثم `database.apply_action(&id, "spam")` — نفس مسار `message_action` تمامًا. الفشل يزيد `failed` ولا يُفشل الأمر.
8. إرجاع `BlockResult`.

```rust
#[tauri::command] pub fn unblock_sender(database, id: String) -> Result<(), AppError>
#[tauri::command] pub fn list_blocked_senders(database, account_id: Option<String>) -> Result<Vec<BlockedSender>, AppError>
```

`unblock_sender`: يقرأ `account_id` من الصف، يحذفه، `apply_blocks(account_id)`. لا يلمس Spam عند المزوّد.

سجّل الأوامر الثلاثة في `invoke_handler` داخل `src-tauri/src/lib.rs`.

### 4.5 `src-tauri/src/sync.rs` — السحب التلقائي

بعد `replace_folder` الناجح داخل `sync_inner`:

```rust
// الرسائل الجديدة من مرسل محظور تُسحب إلى Spam عند المزوّد.
let _ = sweep_blocked(&database, &session, &account).await; // best-effort
```

`sweep_blocked`:

1. `blocked_inbox_ids(&account.id, 20)`.
2. إن كانت فارغة ⇒ خروج.
3. `access_token` مرة واحدة، ثم `mailbox::modify` + `apply_action(id,"spam")` لكل واحدة.
4. **كل الأخطاء تُبتلع** (لا تُفشل المزامنة، ولا تلمس `sync_error`). المزامنة التالية تكمّل الباقي.
5. لا تلمس `sent`/`drafts`/`trash` (مضمون بالاستعلام).

كذلك في `sync_inner`: قبل بناء `SyncReport.unread`، حمّل قواعد الحساب مرة واحدة (`list_blocked_senders(Some(&account.id))`) واستبعد كل رسالة `sender_matches(&message.address, &rules)` — **فلا يُعلن إشعار عن رسالة محظورة**.

> الحقل في `FetchedMessage` اسمه `address` (وليس `sender_addr`؛ هذا اسم العمود في SQLite فقط). لا تضف حقلًا جديدًا.

### 4.6 `src-tauri/src/notify.rs`

لا تغيير جوهري: الاستبعاد يحدث في `sync_inner` قبل `SyncReport`. أضف تعليقًا يوضّح أن الرسائل المحظورة لا تصل هنا أصلًا.

---

## 5. الخدمات و React

### 5.1 `src/types/domain.ts`

- `Mail.blocked: boolean`.
- `export type BlockedSender = { id: string; accountId: string; kind: "address" | "domain"; pattern: string; createdAt: string }`.
- `export type BlockResult = { blocked: number; moved: number; failed: number }`.
- **لا** تضف `"block"` إلى `MessageAction`؛ الحظر ليس إجراء رسالة في المزوّد.

### 5.2 `src/services/contracts.ts`

```ts
blockSender(input: {
  accountId: string;
  address: string;
  blockAddress: boolean;
  blockDomain: boolean;
}): Promise<BlockResult>;
unblockSender(id: string): Promise<void>;
listBlockedSenders(accountId?: string): Promise<BlockedSender[]>;
```

### 5.3 `tauri-service.ts` / `mock-service.ts`

- Tauri: `invoke` مباشر بنفس الأسماء.
- Mock (المعاينة في المتصفح): `Map<accountId, BlockedSender[]>` في الذاكرة؛
  - `blockSender` يضيف القاعدة ويحسب `blocked` على الرسائل عبر `senderMatches` من `block-pattern.ts`، ويعيد `{ blocked, moved: blocked, failed: 0 }`.
  - `unblockSender` يحذف القاعدة ويعيد الحساب.
  - `listMessages` يحسب `blocked` من القواعد عند الإرجاع.
- `src/services/index.ts` لا يتغيّر (يختار المحوّل كما هو).

### 5.4 `src/components/mail/block-pattern.ts` (جديد، خالص + اختبار)

```ts
export function normalizeAddress(raw: string): string | null;
export function parseBlockInput(raw: string): { kind: "address" | "domain"; pattern: string } | null;
export function domainOf(address: string): string;
export function senderMatches(address: string, rules: { kind: "address" | "domain"; pattern: string }[]): boolean;
export function isPublicMailDomain(domain: string): boolean;
```

نفس قواعد Rust حرفيًا (قائمة النطاقات العامة مشتركة نصيًا). تُستخدم في: التحقق من الإدخال اليدوي، وmock-service، واختبارات.

### 5.5 `src/hooks/use-mail-data.ts`

- `useBlockedSenders(accountId)` → `useQuery(["blocked-senders", accountId])`.
- `useBlockSender()` → `useMutation` ثم:
  - `invalidateQueries(["messages", accountId])` و`["blocked-senders"]` و`["accounts"]`.
- `useUnblockSender()` → نفس الإبطال.

لا تحديث تفاؤلي معقّد: الرسائل تُخفى بعد إعادة الجلب، والزر يعرض spinner أثناء الطلب (نفس نمط `useMessageAction`).

---

## 6. الواجهة

### 6.1 الشريط الجانبي — `mail-shell.tsx` (~180)

```ts
{ name: "Blocked", Icon: Ban, count: blockedCount ? String(blockedCount) : "" },
```

بعد **Spam** وقبل **Trash**. `blockedCount = messages.filter(m => m.blocked && m.folder !== "trash").length`.
أضف `Ban` إلى استيرادات `lucide-react`.

### 6.2 `inbox.tsx` — الفرز

- `folderKey === "blocked"`:
  - `refreshFolder = "inbox"` (فتح Inbox يزامن Spam أيضًا).
  - `title = "Blocked"`.
- `inFolder` (~283) بالترتيب:

```ts
if (m.folder === "trash") return folderKey === "trash" && !labelFilter;   // كما هو
if (folderKey === "blocked") return m.blocked;                            // جديد
if (m.blocked) return false;                                              // جديد
```

- `Search` يستثني المحظور تلقائيًا (لأنه يبني على `inFolder` أو على قائمة مفلترة — تحقّق وأضف نفس الشرط إن لزم).
- Empty state للـ Blocked: «No blocked mail» + سطر «Mail from blocked senders is moved to Spam and hidden here.»
- عرض الرأس: زر **Manage** يفتح `BlockedManageDialog`، وزر **Block email** يفتح `BlockAddressDialog`.

### 6.3 `row-actions.ts`

- `RowActionId` += `"block" | "unblock"`، و`RowActionIcon` += `"block" | "unblock"`.
- `MATRIX`: أضف `block` إلى `inbox` و`archive` و`spam`.
- **قبل** `MATRIX[message.folder]`: إن كان `message.blocked` أعد `[unblock, delete, toggleRead]` (الرسالة المحظورة تبقى `folder: "spam"`، فلا يكفي مفتاح المجلد).
- النصوص: `Block sender` / `Unblock sender`.

### 6.4 `row-actions.tsx`

اربط الأيقونتين (`Ban` / `ShieldCheck`) عبر الخريطة الموجودة، ولا تغيّر شيئًا آخر.

### 6.5 `sender-group.tsx` و`sender-group.ts`

- `SenderGroupAction` += `"block"`.
- عنصر `Block sender` أسفل Archive/Trash في القائمة `⋯`.
- `runGroupAction` في `inbox.tsx`: `if (action === "block") openBlockDialog(groupSenderAddress)` — المجموعة تحمل عنوانًا واحدًا (`address` أو `site`)، استخدم العنوان الحقيقي لأول عضو.

### 6.6 لوحة القراءة — `inbox.tsx` (~1822)

بعد زر Delete وقبل الفاصل:

```tsx
<IconButton
  label={message.blocked ? "Unblock sender" : "Block sender"}
  onClick={() => (message.blocked ? unblock() : openBlockDialog(message))}
>
  {message.blocked ? <ShieldCheck /> : <Ban />}
</IconButton>
<IconButton label="Block an address or domain" onClick={() => setBlockAddressOpen(true)}>
  <UserRoundX />
</IconButton>
```

### 6.7 `src/components/mail/block-dialogs.tsx` (جديد)

ثلاثة مكوّنات تستخدم `Dialog` المشترك و`Button` و`mail-primitives`:

1. **`BlockSenderDialog`** — props: `{ accountId, senderName, address, onClose, onDone }`
   - سطر: «Block mail from **Name <a@b.com>**?»
   - Checkbox 1: `Block a@b.com` (checked).
   - Checkbox 2: `Block the whole @b.com` (checked، **disabled** مع سبب إن كان النطاق عامًّا).
   - تنبيه صغير: «Blocked mail moves to Spam at your provider and is hidden from Spam here. It appears under Blocked.»
   - زر **Block** (primary) + **Cancel**.
   - أثناء الطلب: spinner معطّل (نفس نمط compose).
   - Toast بعد النجاح: «Blocked a@b.com — 3 messages moved to Spam» (أو «already blocked»).
2. **`BlockAddressDialog`** — نفس المنطق لكن حقل إدخال؛ `parseBlockInput` يحدّد النوع؛ يقبل `name@domain` أو `@domain` أو `domain`؛ خطأ أسفل الحقل عند عدم الصلاحية.
3. **`BlockedManageDialog`** — قائمة قواعد الحساب (`useBlockedSenders`) بنمط `.setting-row`: النوع + النمط + تاريخ + زر **Remove**؛ زر **Add address** يفتح `BlockAddressDialog` فوقها؛ Empty state.

أضف الأنماط اللازمة في `src/styles.css` (`.block-rule-row`, `.block-dialog-note`) وأعد استخدام `.action-menu` و`.setting-row`.

---

## 7. العدّادات والإشعارات

| المكان | التغيير |
|---|---|
| `notification-utils.ts` `splitAlerts` | استبعد `message.blocked` من `inbox` و`spam` |
| `mail-shell.tsx` عدّاد Spam | `messages.filter(m => m.folder === "spam" && !m.blocked).length` |
| `mail-shell.tsx` عدّاد Inbox | يعتمد على `inboxAlerts` بعد الاستبعاد أعلاه |
| `refresh_unread` (Rust) | `AND blocked = 0` |
| `sync_inner` | استبعاد المحظور من `SyncReport.unread` |
| شارة الأرشيف | لا تغيير |

---

## 8. الحالات الحدّية

1. **Trash أولًا**: رسالة محظورة في Trash تظهر في Trash فقط، ولا تظهر في Blocked (نفس قاعدة Trash الحالية).
2. **Sent/Drafts**: لا تُعلَّم محظورة أبدًا (شرط `folder NOT IN`).
3. **حظر بريد الحساب نفسه**: مرفوض في Rust وفي الواجهة (الزر معطّل مع سبب).
4. **حظر نطاق عام** (`gmail.com` …): مرفوض، وخيار النطاق يُعطّل في النافذة.
5. **عنوان غير صالح**: زر Block معطّل، ورسالة خطأ تحت الحقل.
6. **قاعدة مكرّرة**: `INSERT OR IGNORE` + `UNIQUE` ⇒ لا صفوف مزدوجة، والواجهة تقول «already blocked».
7. **فشل النقل إلى Spam**: الرسالة تبقى مخفية في MailFlow (`blocked=1`) وتُعاد المحاولة في المزامنة التالية؛ `failed` يظهر في الـ toast.
8. **Gmail يحذف Spam بعد 30 يومًا**: البريد المحظور القديم يختفي من المزوّد ومن الكاش. سلوك طبيعي، يُذكر في نص النافذة.
9. **حساب العينة `acc_*`**: يعمل في المعاينة عبر mock فقط؛ Rust يرفضه كما هو الحال الآن.
10. **إلغاء الحظر**: لا يعيد الرسائل من Spam (سلوك مقصود، مذكور في نص التأكيد).
11. **أداء**: `apply_blocks` استعلام واحد لكل صفحة مزامنة، ومعه فهرسان جديدان.

---

## 9. الاختبارات

- **Rust** (`cargo test`): `blocked.rs` — 8 حالات على الأقل (تطبيع، نطاق، نطاق فرعي، عام، غير صالح).
- **TS** (`vitest`): `block-pattern.test.ts` — نفس الحالات، ومطابقة النطاق لا تشمل النطاقات الفرعية.
- **`row-actions.test.ts`**: رسالة `blocked` تحصل على `unblock` لا `block`، ورسالة Spam عادية تحصل على `block`.
- **`notification-utils.test.ts`**: رسالة محظورة غير مقروءة لا تظهر في `all`.
- لا اختبارات UI (لا يوجد إطار رسم في المشروع).

---

## 10. المراحل

### المرحلة 1 — البيانات والنواة (Rust فقط)

1. `migrations.rs`: v13 + `SCHEMA_VERSION = 13` (الرقم حرفيًا داخل الخطوة).
2. `blocked.rs` + اختباراته، وتسجيله في `main.rs`/`lib.rs`.
3. `db/mod.rs`: `apply_blocks` + CRUD + `blocked_inbox_ids` + `blocked` في `list_messages` + `refresh_unread`.
4. `models.rs`: `Mail.blocked`, `BlockedSender`, `BlockResult`.
5. `commands.rs`: الأوامر الثلاثة + التسجيل في `invoke_handler`.
6. `sync.rs`: `sweep_blocked` + استبعاد المحظور من `unread`.
7. التحقق: `cargo check --manifest-path src-tauri/Cargo.toml` ثم `cargo test --manifest-path src-tauri/Cargo.toml`.

**توقف واكتب التقرير.**

### المرحلة 2 — الخدمات والـ Hooks

`domain.ts` → `contracts.ts` → `tauri-service.ts` → `mock-service.ts` → `block-pattern.ts` (+اختبار) → `use-mail-data.ts` (3 hooks).
التحقق: `npm run typecheck && npm test`.

**توقف.**

### المرحلة 3 — الواجهة الأساسية

الشريط الجانبي → `inFolder`/`refreshFolder`/العنوان/Empty state → `block-dialogs.tsx` → زر لوحة القراءة → إجراءات الصف → قائمة المجموعة → CSS.
التحقق: `npm run typecheck && npm run lint && npm test`.

**توقف.**

### المرحلة 4 — الإدارة والعدّادات

`BlockedManageDialog` + زر Manage + زر Block email في رأس القسم → استبعاد المحظور من الجرس وعدّاد Spam → مراجعة النصوص.
التحقق: `npm run typecheck && npm run lint && npm test && npm run build`.

**توقف.**

### المرحلة 5 — التوثيق

`AGENTS.md` (قسم الحظر: v13، المصدر المحلي، السحب التلقائي، استثناء «المزوّد أولًا»، 30 يومًا) + `README.md` إن كان يذكر الفولدات.
التحقق النهائي: `npm run typecheck && npm run lint && npm test && npm run build` + `cargo check`.

---

## 11. المخاطر والتراجع

| الخطر | الأثر | التخفيف |
|---|---|---|
| `INSERT OR REPLACE` يصفّر `blocked` | حظر يختفي بعد مزامنة | `apply_blocks` داخل نفس معاملة الكتابة (بند 3) |
| حظر نطاق عام بالخطأ | حجب بريد كل المرسلين | رفض `is_public_mail_domain` في Rust والواجهة |
| سحب تلقائي بطيء عند قائمة كبيرة | مزامنة أبطأ | سقف 20 لكل مزامنة + best-effort |
| فشل النقل المتكرر | بريد يبقى في Inbox عند المزوّد | مخفي محليًا + إعادة محاولة تلقائية |
| حذف Spam بعد 30 يومًا | فقدان سجل البريد المحظور | مذكور في نص النافذة؛ الأرشفة المحلية تبقى الخيار |
| التراجع | — | احذف الجدول/العمود في خطوة v14 لاحقة، وأزل قسم Blocked؛ لا يمسّ ذلك أي بيانات مزوّد |
