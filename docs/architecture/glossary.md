# Glossary: one name for each thing

State: 2026-12-25. Every document of this folder uses these words, and new code and screens should too. The decisions behind them are in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) and [ADR-0011](../adr/0011-hosting.md).

The last column is the name in the code or in the database. **What stands under "People", "Logging in", "Drawings on the server", "The AI" and "Paying" cannot be used yet:** the tables are written (P15.2a), the server program is not. What is built is said where it is so.

## Words that had two meanings, or two words for one thing

| We say | Instead of | Why |
|---|---|---|
| **Place** = the browser in which an account is logged in | "Place" for what a company buys | "One place at a time" and "you have no place" are two different things. What is bought is a **seat**. In the rules R-70, R-77, R-80 and R-85 "place" means seat |
| **Seat** = what is bought for one person | "Place" of a company, "licence" | See above |
| **Workspace** = what owns drawings | "Tenant", "customer" | `tenant` stays the name in the database |
| **Membership** = that a person belongs to a workspace | "Membership" for what is paid | What is paid is the **subscription**, on the screens too. In the rules R-62 and R-69 "membership" means that. The texts for customers in `docs/legal` still say "membership" and the menu entry *Membership*; they are to follow |
| **Take-over** = the account moves to another place | "Hand over the session" (task P15.6) | "Hand over" is also used for drawings |
| **Passing on** = a drawing gets another holder | "Hand-over" of drawings | See above. In the code it is `hand_over` |
| **Order** = a purchase | "Order" for a command that a program carries out | We say **command** for the second |
| **AI connection** | "Connector", "connection" alone | "Connection" is also the one to the network and to the database |
| **Log** = what people did, for people to read | "Log" for the row of records of a drawing, and for the notes of the server | Those are the **records** and the **server log** |
| **Job** = a render, video or export that runs in a tab | "Job" for work of the server in the background | The second is a **background job** |
| **Server program** = our one process | "The program" (ADR-0011) | In ADR-0009 §4.2 "the program" is what the browser loads. That is the **page** |
| **Build** = one state of BidCad itself | "Version" of BidCad | **Version** is only used for drawings |
| **Session** = an account is logged in | `Session` in the engine | The type in `crates/engine` holds the open drawings of a tab and knows nothing of accounts. We call it the **engine session** |
| **Newest record** of a drawing | "Head" of a drawing | A record has a **head** too: its first, small part |
| **Stop the renewal** | "Cancel" | It ends nothing at once. In the code it is `cancel` |

## People

| Name | What it is | In code and database |
|---|---|---|
| **Person** | A human being. BidCad stores their account, nothing else | – |
| **Account** | One person, one mail address, one password | `accounts` |
| **Former person** | An account that was deleted and emptied. Only a number is left, as long as an order, a log or a drawing of a company names it | `accounts`, `emptied_at` |
| **Workspace** | What owns drawings: one person alone, or a company. There is no drawing without one | `tenants`; `/w/{workspace}` in addresses |
| **Personal workspace** | The workspace everybody gets when signing up. They are its owner and hold all its drawings | `tenants`, kind `person` |
| **Company** | A workspace of several people | `tenants`, kind `company` |
| **Membership** | That an account belongs to a workspace, with one role. It ends when the person leaves | `memberships` |
| **Role** | Owner, administrator or member | role of a `memberships` row |
| **Owner** | Who pays and decides. Each workspace has exactly one. In a company they see the drawings of all their people | role `owner` |
| **Administrator** | Looks after people and seats for the owner. Sees no drawing of others | role `administrator` |
| **Member** | Works on their own drawings | role `member` |
| **Seat** | What is bought for one person. Without a seat nobody works; only the owner of a company may then still look and download | `seats` |
| **Invitation** | A link to join a company, for one mail address, for 7 days | `invites` |
| **Holder** | The person a drawing is with now. One, or nobody while it waits with the owner | "holder" of a `drawings` row |
| **Passing on** | The owner gives a drawing to another holder. That person sees it from then on, not its past | `hand_over` |
| **Leaving** | A person goes from a company, sent away or by themselves: membership, seat and session end, and the drawings stay | `leave`, `company.leave` |
| **Closing a company** | The owner ends it. Nobody sees it any more, and after 30 days it is deleted | `company.close` |
| **Log** | Who did what to people, drawings and the account. Never the content | `audit_log` |

## Logging in

| Name | What it is | In code and database |
|---|---|---|
| **Place** | The browser (exactly: the browser profile) in which an account is logged in. All its tabs are one place; another browser on the same computer is another | shown as "place"; stored with the session |
| **Session** | The server's note that an account is logged in at a place. At most one is live for each account | `sessions` |
| **Present** | The place answered or asked something within the last 2 minutes | – |
| **Activity** | The person's hand, or a job that counts. After 12 hours without it the session ends | – |
| **Take-over** | The person logs in elsewhere and confirms: the new place begins, the old one ends, its work is saved | reason `taken_over` |
| **Login ticket** | What the server gives between the right password and the answer to "BidCad is open elsewhere". Used once, 5 minutes | `login_tickets` |
| **Place key** | A pair of keys the browser makes at login and never gives out. It ties the session to this browser | public half with the session |
| **Proof** | A signature with the place key, about every 4 minutes. It shows that the session was not copied | `/place/proof` |
| **Chain** | The value of the server that goes into the next proof. Used once | – |
| **Place pass** | A short permission, 5 minutes, that a proof brings. Every request needs it | `X-Place-Pass` |
| **Known browser** | A browser in which this account was logged in before | `known_browsers` |
| **New browser** | A known one in which the account has been used for less than 24 hours. It is slow with many drawings and cannot change password or mail address | – |
| **Usual browser** | A known one that is not new | – |
| **Epoch** | A number of the account. When it goes up, every older link, ticket and known browser is dead | – |

## Drawings in the browser

This is built, except where it says so.

| Name | What it is | In the code |
|---|---|---|
| **Drawing** | A plan with its layers, blocks, sheets, 3D objects, cameras and settings. One kind of thing for 2D and 3D | `Drawing` in `crates/doc` |
| **Sheet** | A page of a drawing for printing | `Layout` in `crates/doc` |
| **Command** | One order to the engine: draw a line, move, render. Everything BidCad does to a drawing is a command, by hand or by an AI | `CommandSpec`, the registry in `crates/engine` |
| **Step** | What one *undo* takes back: one command of the person, or one call of an AI however large | – |
| **Record** | What is different in a drawing after one step, as a result and not as a command. *In progress* (P15.5a) | `crates/engine/src/record.rs` on its branch |
| **Committed record** | The older form that exists today: the command and what was entered. Only the recovery after a crash uses it | `Committed` in `crates/protocol` |
| **Digest** | A number worked out from the whole drawing. Two drawings with the same one are the same. It finds mistakes, not lies. *In progress* | – |
| **Journal** | What the browser has written down and not yet sent. Today: one for each tab, not locked, for recovery. *Designed*: one for each account and drawing, **sealed** | `packages/engine-client/src/journal.ts` |
| **Sealed** | Locked with a key of the account, so that the next person at this browser reads nothing. *Designed* | – |
| **Finished file** | A render, video or export that is ready and waits to be saved on the computer | – |
| **Download** | Getting a drawing as a DXF file. Everybody who may open it may do that, also after paying stopped | right `look` |
| **Export** | Any other format, printing included | right `use` |

## Drawings on the server

| Name | What it is | In code and database |
|---|---|---|
| **Batch** | Some records that go to the server together | – |
| **Records of a drawing** | The recent ones, one row each, in order | `drawing_ops` |
| **Block** | Older records packed together into one file | `drawing_history` |
| **Pen** | The right of one tab to write one drawing. A session has at most one, and it follows the work by itself | `drawing_leases` |
| **Upload** | Sending a file in parts. It is allowed at the start and judged at the end | `uploads` |
| **Version** | The whole drawing as it was after a step | `drawing_versions` |
| **Mark** | The version after every 200th step. It stays as long as the drawing | kind `mark` |
| **Version in between** | Made when a drawing is closed or many records have come together. Goes when it is no longer needed | kind `between` |
| **Separate version** | Work that came too late to go on top. Nobody opens it by accident, and nothing is lost | kind `separate` |
| **Version with a name** | *Save* with a name keeps the state of now under it. Stays as long as the drawing | name of a version |
| **Version before the AI** | The state before the first change by an AI, in each drawing and each time it is let in | kind `before_ai` |
| **Whole version, support, difference** | How a version is stored: complete, or as what is different from an older one. The browser needs at most three files for any state | rank of a version |
| **History** | All of it together: the last 1,000 steps one by one, before them the marks | – |
| **File** | Bytes on our disk: a version, a block, a picture somebody placed. Stored once inside one drawing | `blobs` |
| **File store** | Our own small part that puts files on the disk and answers only when they are really there. *In progress* (P15.5e) | `FileStore` |
| **Saved** | On the disk of our server, not only sent | the word on the screen |
| **Bin** | Where a deleted drawing waits for 30 days. Its pen is closed first | `bin_drawing` |

## The AI

| Name | What it is | In code and database |
|---|---|---|
| **AI** | The one the person already has. BidCad has none | – |
| **AI program** | What the person talks to and what calls BidCad (ADR-0009: "AI client") | `oauth_clients` |
| **AI connection** | That one AI program may work for one account. At most one for each account | `ai_connections` |
| **Permission** | The first of its two locks: the person pressed *Allow* once. Lasts until it is ended or was not used for 30 days | `ai_connections`, `ai_tokens` |
| **Activation** | The second lock: the person pressed *Go on* in this session. Ends with the session | active session of an `ai_connections` row |
| **Tool** | What an AI can ask for, such as "read objects" or "render" | `crates/mcp` |
| **Call** | One use of a tool. It is one step and is undone as a whole | `ai.call` on the socket |
| **List of the allowed** | The one file that says which tools and commands an AI may use on the web. *Built*, not used yet | `crates/mcp/web-tools.json` |
| **MCP** | The language in which AI programs ask for tools. On the screens it stands only in the address to copy and under *Show me how* | `/mcp` |

## Paying

| Name | What it is | In code and database |
|---|---|---|
| **Subscription** | What a workspace pays: how many seats, which price, until when | `subscriptions` |
| **Period** | The month, quarter or year that is paid | – |
| **Order** | One purchase of ours: what, how many, how much, for which period. It exists before anybody pays, and once paid it is never open again | `payment_orders` |
| **Renewal** | The order for the next period. We make it, one for each period | purpose `renewal` |
| **Pay now** | Opens the page of the provider for an order that failed | `orders.pay` |
| **Stop the renewal** | Nothing is charged again; everything works until the period ends | `cancel` |
| **Read only** | The state after paying stopped: open and download, nothing else | `read_only` |
| **Payment provider** | The company that takes the money. It is not chosen yet | `PaymentProvider` |
| **Provider message** | What the provider tells us by itself. Only a hint: we then ask what is true | `/payments/{provider}/events` |
| **Daily comparison** | Once a day every payment is matched with every order, and each difference is repaired or told to us | – |
| **Consent** | Which text a person accepted, in which version, and when | – |

## The page and the engine

This is built, except the three folders.

| Name | What it is | In the code |
|---|---|---|
| **Page** | What BidCad runs in a tab: screens, menus, panels | `apps/web`, `packages/workbench` |
| **Engine** | The part that knows drawings and carries out commands. Rust, compiled for the browser | `crates/engine`, `crates/wasm` |
| **Engine session** | The open drawings of one tab, with selection and undo | `Session` in `crates/engine` |
| **Worker** | A part of the page that runs beside it, so that the screen stays free. The engine, the renders and the reader of PDF each have their own | `packages/engine-client/src/*Worker.ts` |
| **Delta** | What changed, sent from the engine to the page after every request | `StateDelta` |
| **Job** | A render, video or export under way in a tab | – |
| **Frame, app, use** | The three folders of the page: what everybody gets, what somebody who may look gets, what somebody who may do everything gets. *Designed* | `/assets/{frame, app, use}` |
| **Host bridge** | How another program can hold the page inside its own. It is how the page gets its files until the server exists | `packages/workbench/src/host` |

## The server and its operation

| Name | What it is | In the code | State |
|---|---|---|---|
| **Server program** | Our one process: routes, socket, AI connection, background jobs | `apps/server`, `crates/server-core` | An empty frame |
| **Machine** | The computer of the company on which it will run, shared with other products | – | Exists |
| **Share** | What BidCad may use of the machine | – | Designed |
| **Proxy** | The program in front that holds the certificate and passes requests on. It is there already and serves the other products too | – | Exists |
| **Socket** | The open line between a tab and the server program | `/ws/place` | Designed |
| **Action key** | A random number for each thing a person does, so that a repeat is recognised | `action_keys`, `Idempotency-Key` | Designed |
| **Outbox** | Mails that are written down and still to be sent | `mail_outbox` | Designed |
| **Background job** | Work of the server that nobody waits for | – | Designed |
| **Delivery** | Bringing a new build to the machine | – | Designed |
| **Daily copy** | A copy of the database on the same machine, against mistakes of our own. **Not** the copy outside, which does not exist (R-95) | – | Designed |
| **Watcher** | A small script that looks every minute and raises alarms | – | Designed |
| **Test system** | A second BidCad with invented drawings, for trying things out | – | Designed |

## Rights

Three words, always the same ones ([ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). They stand in one file, `crates/server-core/permissions.json`. (Until P15.2b changes it, the file has a fourth one, `download`.)

| Right | Means |
|---|---|
| `look` | See the drawing on the screen, its history too, and get it as a DXF file |
| `edit` | Change it |
| `use` | Everything else: export, print, render, video, AI |

**Two walls:** the server program checks who may do what, and the database checks it again by itself. One mistake in one of them opens nothing.
