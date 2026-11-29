//! The archive job runner.
//!
//! Only one job runs at a time. The runner owns the single writer connection,
//! commits one page per transaction, and emits progress the interface can show
//! while the person keeps using the rest of the app.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager};

use super::attachments;
use super::store::{ArchiveStore, FolderState, NewAttachment, NewMessage, PageState, RuleRow};
use super::ArchiveState;
use crate::db::{ArchiveSnapshot, Database, StoredAccount};
use crate::error::AppError;
use crate::models::{ArchiveJob, ArchiveProgress};
use crate::providers::{self, mailbox, FetchedMessage, PageRequest};
use crate::session::Session;
use crate::sync;

/// Matches the cache's page size, so both paths make the same number of calls.
const PAGE_SIZE: u32 = 25;
/// The cheap "pick up new mail" pass stops after this many pages.
const MAX_INCREMENTAL_PAGES: usize = 5;

/// Counters shared by every job shape, so progress reads the same everywhere.
#[derive(Debug, Default)]
struct Counters {
    processed: i64,
    archived: i64,
    skipped: i64,
}

/// One message in the shape the archive writer needs, owned so a page can be
/// prepared once and then borrowed by the SQL layer.
struct PreparedMessage {
    provider_id: String,
    rfc_message_id: String,
    in_reply_to: String,
    references: String,
    folder: String,
    sender_name: String,
    sender_addr: String,
    recipients: String,
    subject: String,
    preview: String,
    received_at: String,
    is_read: bool,
    is_starred: bool,
    is_important: bool,
    has_attachments: bool,
    label_ids: String,
    body_text: String,
    body_html: String,
    links: String,
    unsubscribe: String,
    attachments: Vec<PreparedAttachment>,
}

struct PreparedAttachment {
    attachment_id: String,
    provider_id: String,
    filename: String,
    mime_type: String,
    size_bytes: i64,
}

/// Starts a selected-message backup and reports its progress to the interface.
pub async fn run_messages(app: AppHandle, message_ids: Vec<String>) {
    let database = app.state::<Database>();
    let session = app.state::<Session>();
    let archive = app.state::<ArchiveState>();

    let Some(job) = archive.current_job() else {
        return;
    };

    let store = match archive.store(&database) {
        Ok(store) => store,
        Err(error) => {
            finish(&app, &archive, &job, Err(error), &Counters::default(), None);
            return;
        }
    };

    if let Err(error) = store.begin_run(&job.id, &job.kind, &job.account_id, &job.target) {
        finish(&app, &archive, &job, Err(error), &Counters::default(), Some(&store));
        return;
    }

    let mut counters = Counters::default();
    let outcome = messages_inner(
        &app,
        &database,
        &session,
        &store,
        &archive,
        &job,
        &message_ids,
        &mut counters,
    )
    .await;

    finish(&app, &archive, &job, outcome, &counters, Some(&store));
}

/// Starts a folder crawl, resuming from its own cursor.
pub async fn run_folder(
    app: AppHandle,
    account_id: String,
    folder: String,
    full: bool,
) {
    let database = app.state::<Database>();
    let session = app.state::<Session>();
    let archive = app.state::<ArchiveState>();

    let Some(job) = archive.current_job() else {
        return;
    };

    let store = match archive.store(&database) {
        Ok(store) => store,
        Err(error) => {
            finish(&app, &archive, &job, Err(error), &Counters::default(), None);
            return;
        }
    };

    if let Err(error) = store.begin_run(&job.id, &job.kind, &job.account_id, &job.target) {
        finish(&app, &archive, &job, Err(error), &Counters::default(), Some(&store));
        return;
    }

    let mut counters = Counters::default();
    let outcome = folder_inner(
        &app,
        &database,
        &session,
        &store,
        &archive,
        &job,
        &account_id,
        &folder,
        full,
        &mut counters,
    )
    .await;

    finish(&app, &archive, &job, outcome, &counters, Some(&store));
}

/// Starts a sender-rule run against the provider's own search.
pub async fn run_rule(app: AppHandle, rule_id: String, full: bool) {
    let database = app.state::<Database>();
    let session = app.state::<Session>();
    let archive = app.state::<ArchiveState>();

    let Some(job) = archive.current_job() else {
        return;
    };

    let store = match archive.store(&database) {
        Ok(store) => store,
        Err(error) => {
            finish(&app, &archive, &job, Err(error), &Counters::default(), None);
            return;
        }
    };

    let rule = match store.rule(&rule_id) {
        Ok(Some(rule)) => rule,
        Ok(None) => {
            finish(
                &app,
                &archive,
                &job,
                Err(AppError::InvalidData("That rule no longer exists.".into())),
                &Counters::default(),
                Some(&store),
            );
            return;
        }
        Err(error) => {
            finish(&app, &archive, &job, Err(error), &Counters::default(), Some(&store));
            return;
        }
    };

    if let Err(error) = store.begin_run(&job.id, &job.kind, &job.account_id, &job.target) {
        finish(&app, &archive, &job, Err(error), &Counters::default(), Some(&store));
        return;
    }

    let mut counters = Counters::default();
    let outcome = rule_inner(
        &app,
        &database,
        &session,
        &store,
        &archive,
        &job,
        &rule,
        full,
        &mut counters,
    )
    .await;

    // A rule's list row reports its own outcome; a cancelled run is not a
    // failure, and the pages it committed still count.
    let error = match &outcome {
        Ok(()) | Err(AppError::Cancelled) => None,
        Err(error) => Some(error.to_string()),
    };
    let added = if error.is_none() {
        counters.archived
    } else {
        0
    };
    let _ = store.mark_rule(&rule.id, added, error.as_deref());

    finish(&app, &archive, &job, outcome, &counters, Some(&store));
}

async fn messages_inner(
    app: &AppHandle,
    database: &Database,
    session: &Session,
    store: &ArchiveStore,
    archive: &ArchiveState,
    job: &ArchiveJob,
    message_ids: &[String],
    counters: &mut Counters,
) -> Result<(), AppError> {
    let real: HashSet<String> = database
        .real_accounts()?
        .into_iter()
        .map(|account| account.id)
        .collect();

    let mut tokens: HashMap<String, String> = HashMap::new();

    for id in message_ids {
        if archive.cancelled() {
            return Err(AppError::Cancelled);
        }

        let snapshot = match database.archive_snapshot(id) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                counters.skipped += 1;
                emit(app, archive, job, counters, "", Some(error.to_string()));
                continue;
            }
        };

        if !real.contains(&snapshot.account_id) {
            counters.skipped += 1;
            emit(
                app,
                archive,
                job,
                counters,
                "",
                Some("Sample accounts have no mailbox to archive.".into()),
            );
            continue;
        }

        let account = database
            .stored_account(&snapshot.account_id)?
            .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
        let identity = database
            .account(&snapshot.account_id)?
            .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;

        let token = match tokens.get(&account.id) {
            Some(token) => token.clone(),
            None => match sync::access_token(database, session, &account).await {
                Ok(token) => {
                    tokens.insert(account.id.clone(), token.clone());
                    token
                }
                Err(AppError::ReconnectRequired) => {
                    counters.skipped += 1;
                    continue;
                }
                Err(error) => return Err(error),
            },
        };

        store.upsert_account(
            &account.id,
            &account.kind,
            &identity.email,
            &identity.name,
            &Utc::now().to_rfc3339(),
        )?;

        let prepared = prepare_snapshot(&snapshot);
        counters.processed += 1;

        let known = store.known_provider_ids(&account.id, &[prepared.provider_id.clone()])?;
        if !known.contains(&prepared.provider_id) {
            counters.archived += 1;
        }

        write_prepared(
            store,
            &account.id,
            std::slice::from_ref(&prepared),
            "messages",
            None,
            None,
            None,
            false,
            0,
        )?;

        download_attachments(
            app, archive, session, store, job, &account, &token, std::slice::from_ref(&prepared),
            counters,
        )
        .await?;

        emit(app, archive, job, counters, "", None);
    }

    Ok(())
}

async fn folder_inner(
    app: &AppHandle,
    database: &Database,
    session: &Session,
    store: &ArchiveStore,
    archive: &ArchiveState,
    job: &ArchiveJob,
    account_id: &str,
    folder: &str,
    full: bool,
    counters: &mut Counters,
) -> Result<(), AppError> {
    let account = database
        .stored_account(account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;

    if !database
        .real_accounts()?
        .iter()
        .any(|candidate| candidate.id == account.id)
    {
        return Err(AppError::InvalidData(
            "Sample accounts have no mailbox to archive.".into(),
        ));
    }

    let provider = providers::for_kind(&account.kind).ok_or_else(|| {
        AppError::InvalidData("This build cannot read that account type.".into())
    })?;
    if !provider.folders().contains(&folder) {
        return Err(AppError::InvalidData(format!(
            "This account has no folder called {folder}."
        )));
    }

    let state = store.folder_state(&account.id, folder)?;
    let token = sync::access_token(database, session, &account).await?;

    // `crawl` saves the folder cursor with every committed page, so an error or
    // a cancel already leaves the resumable state behind.
    crawl(
        app,
        session,
        store,
        archive,
        job,
        &account,
        &token,
        Some(folder),
        None,
        None,
        state,
        full,
        counters,
    )
    .await
}

async fn rule_inner(
    app: &AppHandle,
    database: &Database,
    session: &Session,
    store: &ArchiveStore,
    archive: &ArchiveState,
    job: &ArchiveJob,
    rule: &RuleRow,
    full: bool,
    counters: &mut Counters,
) -> Result<(), AppError> {
    let account = database
        .stored_account(&rule.account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;

    if !database
        .real_accounts()?
        .iter()
        .any(|candidate| candidate.id == account.id)
    {
        return Err(AppError::InvalidData(
            "Sample accounts have no mailbox to archive.".into(),
        ));
    }

    let state = store.rule_state(&rule.id)?;
    let token = sync::access_token(database, session, &account).await?;

    // As with a folder, each committed page saves the rule cursor itself.
    crawl(
        app,
        session,
        store,
        archive,
        job,
        &account,
        &token,
        None,
        Some(&rule.id),
        Some(&rule.pattern),
        state,
        full,
        counters,
    )
    .await
}

/// The shared page loop for a folder and a sender rule.
#[allow(clippy::too_many_arguments)]
async fn crawl(
    app: &AppHandle,
    session: &Session,
    store: &ArchiveStore,
    archive: &ArchiveState,
    job: &ArchiveJob,
    account: &StoredAccount,
    token: &str,
    folder: Option<&str>,
    rule_id: Option<&str>,
    query: Option<&str>,
    state: FolderState,
    full: bool,
    counters: &mut Counters,
) -> Result<(), AppError> {
    let provider = providers::for_kind(&account.kind).ok_or_else(|| {
        AppError::InvalidData("This build cannot read that account type.".into())
    })?;

    // A completed archive only needs the newest pages until one page is fully
    // known. An unfinished one resumes exactly where it stopped.
    let incremental = state.completed && !full;
    let mut cursor = if full { None } else { state.cursor.clone() };
    let mut archived_total = state.archived;
    let mut pages = 0usize;
    let source = if rule_id.is_some() { "rule" } else { "folder" };

    loop {
        if archive.cancelled() {
            return Err(AppError::Cancelled);
        }

        let page = match provider
            .fetch_folder(PageRequest {
                http: &session.http,
                access_token: token,
                folder: folder.unwrap_or(""),
                limit: PAGE_SIZE,
                cursor: cursor.as_deref(),
                query,
            })
            .await
        {
            Ok(page) => page,
            Err(error) => {
                save_state(store, account, folder, rule_id, cursor.as_deref(), false, archived_total, Some(&error.to_string()))?;
                return Err(error);
            }
        };

        pages += 1;
        let ids: Vec<String> = page
            .messages
            .iter()
            .map(|message| message.provider_id.clone())
            .collect();
        let known = store.known_provider_ids(&account.id, &ids)?;
        let new_count = ids
            .iter()
            .filter(|id| !known.contains(*id))
            .count() as i64;

        // The cheap pass is done once a whole page is already archived.
        if incremental && new_count == 0 {
            save_state(
                store,
                account,
                folder,
                rule_id,
                None,
                true,
                archived_total,
                None,
            )?;
            break;
        }

        let prepared: Vec<PreparedMessage> = page
            .messages
            .iter()
            .map(|message| prepare(message))
            .collect();
        counters.processed += prepared.len() as i64;
        counters.archived += new_count;
        archived_total += new_count;

        let current = prepared
            .last()
            .map(|message| message.subject.clone())
            .unwrap_or_default();
        let next = page.next_page_token.clone();
        let completed = next.is_none();

        write_prepared(
            store,
            &account.id,
            &prepared,
            source,
            folder,
            rule_id,
            next.as_deref(),
            completed,
            archived_total,
        )?;

        download_attachments(
            app, archive, session, store, job, account, token, &prepared, counters,
        )
        .await?;

        emit(app, archive, job, counters, &current, None);
        cursor = next;

        if completed || (incremental && pages >= MAX_INCREMENTAL_PAGES) {
            save_state(
                store,
                account,
                folder,
                rule_id,
                None,
                true,
                archived_total,
                None,
            )?;
            break;
        }

        pause().await;
    }

    Ok(())
}

fn save_state(
    store: &ArchiveStore,
    account: &StoredAccount,
    folder: Option<&str>,
    rule_id: Option<&str>,
    cursor: Option<&str>,
    completed: bool,
    archived: i64,
    error: Option<&str>,
) -> Result<(), AppError> {
    match (folder, rule_id) {
        (Some(folder), _) => store.set_folder_state(
            &account.id,
            folder,
            cursor,
            completed,
            archived,
            error,
        ),
        (None, Some(rule_id)) => {
            let _ = error;
            store.set_rule_state(rule_id, cursor, completed, archived)
        }
        (None, None) => Ok(()),
    }
}

fn prepare(message: &FetchedMessage) -> PreparedMessage {
    let attachments = message
        .attachments
        .iter()
        .enumerate()
        .map(|(index, attachment)| PreparedAttachment {
            attachment_id: if attachment.provider_id.is_empty() {
                format!("{index}:{}", attachment.filename)
            } else {
                attachment.provider_id.clone()
            },
            provider_id: attachment.provider_id.clone(),
            filename: attachment.filename.clone(),
            mime_type: attachment.mime_type.clone(),
            size_bytes: attachment.size as i64,
        })
        .collect();

    PreparedMessage {
        provider_id: message.provider_id.clone(),
        rfc_message_id: message.rfc_message_id.clone(),
        in_reply_to: message.in_reply_to.clone(),
        references: message.references.clone(),
        folder: message.folder.clone(),
        sender_name: message.sender.clone(),
        sender_addr: message.address.clone(),
        recipients: message.recipients.clone(),
        subject: message.subject.clone(),
        preview: message.preview.clone(),
        received_at: message.received_at.clone(),
        is_read: !message.unread,
        is_starred: message.starred,
        is_important: message.important,
        has_attachments: message.has_attachments || !message.attachments.is_empty(),
        label_ids: message.label_ids.join(","),
        body_text: message.body.clone(),
        // Defense in depth: the cache already sanitized, and the archive
        // sanitizes again so a later build can never open unsafe HTML.
        body_html: providers::text::sanitize_html(&message.body_html),
        links: serde_json::to_string(&message.links).unwrap_or_else(|_| "[]".into()),
        unsubscribe: message
            .unsubscribe
            .as_ref()
            .and_then(|value| serde_json::to_string(value).ok())
            .unwrap_or_default(),
        attachments,
    }
}

fn prepare_snapshot(snapshot: &ArchiveSnapshot) -> PreparedMessage {
    let attachments = snapshot
        .attachments
        .iter()
        .enumerate()
        .map(|(index, attachment)| PreparedAttachment {
            attachment_id: if attachment.attachment_id.is_empty() {
                format!("{index}:{}", attachment.filename)
            } else {
                attachment.attachment_id.clone()
            },
            provider_id: attachment.provider_id.clone(),
            filename: attachment.filename.clone(),
            mime_type: attachment.mime_type.clone(),
            size_bytes: attachment.size_bytes,
        })
        .collect();

    PreparedMessage {
        provider_id: snapshot.provider_id.clone(),
        rfc_message_id: String::new(),
        in_reply_to: String::new(),
        references: String::new(),
        folder: snapshot.folder.clone(),
        sender_name: snapshot.sender_name.clone(),
        sender_addr: snapshot.sender_addr.clone(),
        recipients: snapshot.recipients.clone(),
        subject: snapshot.subject.clone(),
        preview: snapshot.preview.clone(),
        received_at: snapshot.received_at.clone(),
        is_read: snapshot.is_read,
        is_starred: snapshot.is_starred,
        is_important: snapshot.is_important,
        has_attachments: !snapshot.attachments.is_empty(),
        label_ids: snapshot.label_ids.clone(),
        body_text: snapshot.body_text.clone(),
        body_html: providers::text::sanitize_html(&snapshot.body_html),
        links: if snapshot.links.trim().is_empty() {
            "[]".into()
        } else {
            snapshot.links.clone()
        },
        unsubscribe: snapshot.unsubscribe.clone(),
        attachments,
    }
}

#[allow(clippy::too_many_arguments)]
fn write_prepared(
    store: &ArchiveStore,
    account_id: &str,
    prepared: &[PreparedMessage],
    source: &str,
    folder: Option<&str>,
    rule_id: Option<&str>,
    cursor: Option<&str>,
    completed: bool,
    archived: i64,
) -> Result<(), AppError> {
    if prepared.is_empty() {
        return Ok(());
    }

    let cap = store.max_attachment_bytes()?;
    let messages: Vec<NewMessage<'_>> = prepared
        .iter()
        .map(|message| NewMessage {
            account_id,
            provider_id: &message.provider_id,
            rfc_message_id: &message.rfc_message_id,
            in_reply_to: &message.in_reply_to,
            references: &message.references,
            folder: &message.folder,
            sender_name: &message.sender_name,
            sender_addr: &message.sender_addr,
            recipients: &message.recipients,
            cc: "",
            subject: &message.subject,
            preview: &message.preview,
            received_at: &message.received_at,
            is_read: message.is_read,
            is_starred: message.is_starred,
            is_important: message.is_important,
            has_attachments: message.has_attachments,
            label_ids: &message.label_ids,
            body_text: &message.body_text,
            body_html: &message.body_html,
            links: &message.links,
            unsubscribe: &message.unsubscribe,
            source,
        })
        .collect();

    let mut attachments = Vec::new();
    for message in prepared {
        for attachment in &message.attachments {
            let too_large = attachment.size_bytes > cap;
            attachments.push(NewAttachment {
                account_id,
                provider_id: &message.provider_id,
                attachment_id: &attachment.attachment_id,
                filename: &attachment.filename,
                mime_type: &attachment.mime_type,
                size_bytes: attachment.size_bytes,
                is_inline: false,
                sha256: "",
                relative_path: "",
                state: if too_large { "too_large" } else { "metadata" },
                error: "",
            });
        }
    }

    store.write_page(
        &messages,
        &attachments,
        &PageState {
            account_id,
            folder,
            rule_id,
            cursor,
            completed,
            archived,
            error: None,
        },
    )
}

#[allow(clippy::too_many_arguments)]
async fn download_attachments(
    app: &AppHandle,
    archive: &ArchiveState,
    session: &Session,
    store: &ArchiveStore,
    job: &ArchiveJob,
    account: &StoredAccount,
    token: &str,
    prepared: &[PreparedMessage],
    counters: &mut Counters,
) -> Result<(), AppError> {
    let cap = store.max_attachment_bytes()?;
    let root = store.root().to_path_buf();

    for message in prepared {
        for attachment in &message.attachments {
            if archive.cancelled() {
                return Err(AppError::Cancelled);
            }

            if attachment.size_bytes > cap {
                continue;
            }
            if store.attachment_is_stored(
                &account.id,
                &message.provider_id,
                &attachment.attachment_id,
            )? {
                continue;
            }

            if attachment.provider_id.is_empty() {
                record_attachment(
                    store,
                    account,
                    message,
                    attachment,
                    attachment.size_bytes,
                    "",
                    "",
                    "failed",
                    "The provider did not give this attachment an id.",
                )?;
                counters.skipped += 1;
                continue;
            }

            match mailbox::download_attachment(
                &session.http,
                token,
                &account.kind,
                &message.provider_id,
                &attachment.provider_id,
            )
            .await
            {
                Ok(bytes) => {
                    if bytes.len() as i64 > cap {
                        record_attachment(
                            store,
                            account,
                            message,
                            attachment,
                            bytes.len() as i64,
                            "",
                            "",
                            "too_large",
                            "",
                        )?;
                        continue;
                    }

                    let hash = attachments::hash_bytes(&bytes);
                    let extension = attachments::sanitize_extension(&attachment.filename);
                    let relative = attachments::sharded_relative(&hash, &extension);
                    attachments::write_atomic(&root, &relative, &bytes)?;

                    record_attachment(
                        store,
                        account,
                        message,
                        attachment,
                        bytes.len() as i64,
                        &hash,
                        &relative,
                        "stored",
                        "",
                    )?;
                }
                Err(AppError::ReconnectRequired) => return Err(AppError::ReconnectRequired),
                Err(error) => {
                    record_attachment(
                        store,
                        account,
                        message,
                        attachment,
                        attachment.size_bytes,
                        "",
                        "",
                        "failed",
                        &error.to_string(),
                    )?;
                    counters.skipped += 1;
                    emit(app, archive, job, counters, "", Some(error.to_string()));
                }
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn record_attachment(
    store: &ArchiveStore,
    account: &StoredAccount,
    message: &PreparedMessage,
    attachment: &PreparedAttachment,
    size_bytes: i64,
    sha256: &str,
    relative_path: &str,
    state: &str,
    error: &str,
) -> Result<(), AppError> {
    store.upsert_attachments(&[NewAttachment {
        account_id: &account.id,
        provider_id: &message.provider_id,
        attachment_id: &attachment.attachment_id,
        filename: &attachment.filename,
        mime_type: &attachment.mime_type,
        size_bytes,
        is_inline: false,
        sha256,
        relative_path,
        state,
        error,
    }])
}

fn emit(
    app: &AppHandle,
    archive: &ArchiveState,
    job: &ArchiveJob,
    counters: &Counters,
    current: &str,
    error: Option<String>,
) {
    let Some(updated) = archive.update_progress(
        counters.processed,
        counters.archived,
        counters.skipped,
        current,
    ) else {
        return;
    };

    let _ = app.emit(
        "archive://progress",
        ArchiveProgress {
            job_id: job.id.clone(),
            kind: updated.kind,
            target: updated.target,
            processed: updated.processed,
            archived: updated.archived,
            skipped: updated.skipped,
            current: updated.current,
            error,
        },
    );
}

fn finish(
    app: &AppHandle,
    archive: &ArchiveState,
    job: &ArchiveJob,
    outcome: Result<(), AppError>,
    counters: &Counters,
    store: Option<&ArchiveStore>,
) {
    let (status, error) = match outcome {
        Ok(()) => ("done", String::new()),
        Err(AppError::Cancelled) => ("cancelled", String::new()),
        Err(error) => ("failed", error.to_string()),
    };

    if let Some(store) = store {
        let _ = store.finish_run(&job.id, status, counters.archived, counters.skipped, &error);
        if status != "failed" {
            let _ = store.measure_size();
        }
    }

    let Some(finished) = archive.finish_job(status) else {
        return;
    };

    let message = match status {
        "done" => format!("Backup finished: {} messages archived.", counters.archived),
        "cancelled" => "Backup cancelled. It resumes from the last saved page.".to_string(),
        _ => error,
    };

    let _ = app.emit(
        "archive://finished",
        serde_json::json!({ "job": finished, "message": message }),
    );
}

/// A small pause with jitter keeps a full scan gentle on provider quotas.
async fn pause() {
    let jitter = rand::random::<u64>() % 150;
    tokio::time::sleep(Duration::from_millis(250 + jitter)).await;
}
