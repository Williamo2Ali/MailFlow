PS E:\Email> npm run tauri dev                                                                     
                                                                                                   
> mailflow@0.1.0 tauri                                                                  
> tauri dev

     Running BeforeDevCommand (`npm run dev`)

> mailflow@0.1.0 dev
> vite

12:43:24 AM [vite] (client) Re-optimizing dependencies because vite config has changed

  VITE v8.1.7  ready in 1143 ms

  ➜  Local:   http://localhost:5173/
  ➜  Network: use --host to expose
     Running DevCommand (`cargo  run --no-default-features --color always --`)
        Info Watching E:\Email\src-tauri for changes...
   Compiling mailflow v0.1.0 (E:\Email\src-tauri)
error[E0425]: cannot find value `config` in this scope      
  --> src\sync.rs:70:49
   |
70 |     let token = access_token(database, session, config, account).await?;
   |                                                 ^^^^^^ not found in this scope

error[E0425]: cannot find value `config` in this scope      
   --> src\sync.rs:149:49
    |
149 |     let token = access_token(database, session, config, account).await?;
    |                                                 ^^^^^^ not found in this scope

warning: unused imports: `LabelColor` and `OutgoingAttachment`
  --> src\providers\google.rs:9:64
   |
 9 |     DraftHeaders, DraftRef, FetchedAttachment, FetchedMessage, LabelColor, MailProvider,
   |                                                                ^^^^^^^^^^
10 |     MessagePage, OutgoingAttachment, OutgoingMessage, PageRequest, RemoteLabel,
   |                  ^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:243:17
    |
243 |     let token = sync::access_token(&database, &session, &config, &account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
243 -     let token = sync::access_token(&database, &session, &config, &account).await?;
243 +     let token = sync::access_token(&database, &session, &account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:267:17
    |
267 |     let token = sync::access_token(&database, &session, &config, &account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
267 -     let token = sync::access_token(&database, &session, &config, &account).await?;
267 +     let token = sync::access_token(&database, &session, &account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:287:17
    |
287 |     let token = sync::access_token(&database, &session, &config, &account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
287 -     let token = sync::access_token(&database, &session, &config, &account).await?;
287 +     let token = sync::access_token(&database, &session, &account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:354:17
    |
354 |     let token = sync::access_token(&database, &session, &config, &context.account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
354 -     let token = sync::access_token(&database, &session, &config, &context.account).await?;
354 +     let token = sync::access_token(&database, &session, &context.account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:417:17
    |
417 |     let token = sync::access_token(&database, &session, &config, &context.account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
417 -     let token = sync::access_token(&database, &session, &config, &context.account).await?;
417 +     let token = sync::access_token(&database, &session, &context.account).await?;
    |

error[E0061]: this function takes 5 arguments but 6 arguments were supplied
   --> src\commands.rs:470:13
    |
470 |     let _ = sync::sync_account(
    |             ^^^^^^^^^^^^^^^^^^
...
473 |         &config,
    |         ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:19:14
    |
 19 | pub async fn sync_account(
    |              ^^^^^^^^^^^^
help: remove the extra argument
    |
472 -         &session,
473 -         &config,
472 +         &session,
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:510:17
    |
510 |     let token = sync::access_token(&database, &session, &config, &account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
510 -     let token = sync::access_token(&database, &session, &config, &account).await?;
510 +     let token = sync::access_token(&database, &session, &account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\commands.rs:761:17
    |
761 |     let token = sync::access_token(&database, &session, &config, &account).await?;
    |                 ^^^^^^^^^^^^^^^^^^                      ------- unexpected argument #3 of type `&ClientConfig`
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
761 -     let token = sync::access_token(&database, &session, &config, &account).await?;
761 +     let token = sync::access_token(&database, &session, &account).await?;
    |

error[E0308]: mismatched types                              
  --> src\providers\mailbox.rs:81:21
   |
81 |         "google" => google::rename_label(http, token, provider_id, name).await,
   |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Result<(), AppError>`, found `Result<RemoteLabel, AppError>`
   |
   = note: expected enum `Result<(), _>`
              found enum `Result<RemoteLabel, _>`

error[E0308]: mismatched types                              
   --> src\providers\mailbox.rs:134:21
    |
134 |         "google" => google::send_draft(http, token, draft_id).await,
    |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Result<(), AppError>`, found `Result<String, AppError>`
    |
    = note: expected enum `Result<(), _>`
               found enum `Result<std::string::String, _>`

error[E0382]: borrow of partially moved value: `folder`     
   --> src\providers\microsoft.rs:260:46
    |
260 |         folders.insert(folder.id, folder_key(&folder));
    |                        ---------             ^^^^^^^ value borrowed here after partial move
    |                        |
    |                        value partially moved here
    |
    = note: partial move occurs because `folder.id` has type `std::string::String`, which does not implement the `Copy` trait

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\sync.rs:70:17
    |
 70 |     let token = access_token(database, session, config, account).await?;
    |                 ^^^^^^^^^^^^                    ------ unexpected argument #3
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
 70 -     let token = access_token(database, session, config, account).await?;
 70 +     let token = access_token(database, session, account).await?;
    |

error[E0061]: this function takes 3 arguments but 4 arguments were supplied
   --> src\sync.rs:149:17
    |
149 |     let token = access_token(database, session, config, account).await?;
    |                 ^^^^^^^^^^^^                    ------ unexpected argument #3
    |
note: function defined here
   --> src\sync.rs:182:21
    |
182 | pub(crate) async fn access_token(
    |                     ^^^^^^^^^^^^
help: remove the extra argument
    |
149 -     let token = access_token(database, session, config, account).await?;
149 +     let token = access_token(database, session, account).await?;
    |

Some errors have detailed explanations: E0061, E0308, E0382, E0425.
For more information about an error, try `rustc --explain E0061`.
warning: `mailflow` (lib) generated 1 warning               
error: could not compile `mailflow` (lib) due to 15 previous errors; 1 warning emitted
