# When data got out: whom to tell, when, and with which words

For us, not for customers. Version 2 · 2026-12-25 · goes with [ADR-0011 §9](../adr/0011-hosting.md), which says how the machine is handled. Sources and their dates: [README](README.md).

**When this applies:** somebody saw, took, changed or deleted data who had no right to, or there is good reason to believe so. Also: a mail with data to the wrong person, a lost or taken-over computer with access to the server or on which BidCad is built, and a leak at a service that works for us.

**The clock starts when we have good reason to believe it, not when we are certain.** Write down that moment, in UTC and in Eastern Time.

**Who leads:** the first of the two people who get the alarms ([ADR-0011 §5](../adr/0011-hosting.md)) who learns of it. The other one checks each text before it goes out. If the owner is neither of them, call the owner in the first hour.

## The first hours

| By | Do | How |
|---|---|---|
| **15 minutes** | Write down the time, who noticed, and what was seen | Begin the record of the incident (below). Not on the affected machine |
| | Stop it | `bidcad-server end-all-sessions` ends every session and every AI, and makes the open links in mails void. **If the scrambled passwords may be out:** `end-all-sessions --new-passwords`, and nobody gets in with the old password alone. Not enough? Take BidCad's route away. The other products run on |
| **1 hour** | Keep the traces, **before** anything is restarted or cleaned | Logs, `audit_log`, the running image, the list of containers, the log of the proxy. Copy them off the machine. They hold personal data: only the two people may have them |
| | Change the secrets | The list of ADR-0011 §7, and the owner's logins at the domain, hosting, mail and payment companies. The key for deliveries too. **Journals: a new secret first; the older one stays behind it** until the time is over that the texts for customers name for unsent work, and then goes ([operation, 5](../architecture/operation.md#5-secrets)) |
| **4 hours** | Was it somebody else's fault too? | Ask the hosting company, payment provider and mail service in writing what they know |
| | First answer to: which data, whose, from when to when | `audit_log` shows what accounts did. **If somebody was on the machine itself, everybody counts as affected,** and the daily copies of the database count as taken. If the computer that builds is concerned: since when, and which builds were delivered from it |
| **24 hours** | A list of the people affected, with state and mail address, and the number for each state | From the accounts; if the server is lost, from the payment provider. For people named in drawings: the list of companies and drawings |
| | Decide with the tables below: whom, by when | Both people, in writing with the reason |
| | Report the crime | FBI: [ic3.gov](https://www.ic3.gov). If the police ask in writing that we wait, keep the letter; only that stops a clock |
| **72 hours** | **Tell every company whose drawings are affected.** We promised 3 days | Text B |
| **7 days** | Our aim for telling every person affected | Text A |
| **30 days** | **The last day of the law** for people and most authorities | See below |
| Afterwards | Write what happened, close the hole, add the test that would have found it | Keep the record for 5 years |

**Do not:** pay blackmail without the owner's decision; write "no data was taken" before we know; delete anything to tidy up; wait with the notice until everything is known. What is missing is sent later.

## Does the law oblige us?

Nearly every state asks two questions: is it a **name together with** a social security, identity document, card or bank account number, health or biometric data? Or is it a **mail address or user name together with a password** that opens an account?

BidCad stores neither of the first kind, by its rules, but a drawing can hold it all the same. Passwords are stored so that they cannot be read back. Whether that is enough depends on how they were taken, so:

| What got out | The law | We |
|---|---|---|
| The table of accounts, with the scrambled passwords | Not clear in every state | **Treat it as a duty.** Tell everybody, and make everybody choose a new password (`--new-passwords`) |
| Names and mail addresses only | Mostly no duty | Tell the people anyway |
| Drawings | A duty only if such numbers are in them; towards the companies always, by our agreement | Tell the company or person whose drawings they are |
| Passwords that could be read (for example from a changed login page) | Duty | Tell everybody at once |
| Files that were encrypted, and the key is safe | Mostly no duty | Write down why |

**One rule instead of fifty:** we treat everybody by the strictest law we know. So nobody waits longer than 30 days, wherever they live, and the size does not matter for telling people. Only the authorities differ.

## Whom to tell, by place

| Place | The people | The authority | Notes |
|---|---|---|---|
| **Florida** | At most 30 days | Department of Legal Affairs (Attorney General), at most 30 days, from **500** people in Florida on | With good cause sent in writing within those 30 days, 15 more for the people. If we decide that no harm is likely and tell nobody: only after asking the police, in writing, kept 5 years, and sent to the Department within 30 days |
| **California** | At most 30 days | Attorney General, at most 15 days after telling the people, from **more than 500** on | Title and headings are prescribed: text A has them |
| **New York** | At most 30 days | Attorney General, Department of State and State Police, **from the first person on**, together with telling the people | By mail only to those who ticked the voluntary box, and with a list of what was sent. The others by post or telephone. If their mail address with a password that works is what got out, not by mail but in BidCad, at the browser they usually use |
| **Texas** | At most 60 days | Attorney General, by the form on its website, at most 30 days, from **250** on | |
| **Colorado** | At most 30 days | Attorney General, at most 30 days, from **500** on | With passwords: tell people to change them here and wherever they used the same |
| **Washington** | At most 30 days | Attorney General, at most 30 days, from **more than 500** on | |
| **Puerto Rico** | As soon as possible | Department of Consumer Affairs, **at most 10 days** | The shortest one we know |
| **Every other state** | At most 30 days, our rule | On day 1, look at the attorney general's page of each state on the list. Many want a notice, some before the people are told, some from the first person on | Send these by day 10 at the latest, together with Puerto Rico |
| **European Union, United Kingdom** | Without delay when the risk is high | Authority for data protection, **72 hours** | We do not sell there. If a company's drawings hold data of people there, that is the company's duty, and it needs our notice fast |

**Credit agencies** (Equifax, Experian, TransUnion): when more than 1,000 people are told at once. Only the time, the number and the text.

**Others:** the payment provider, if payments are concerned, by its agreement; the insurance, if there is one.

**What the Florida authority wants to know,** and it covers most others: what happened; how many people in the state; what we offer them for free; a copy of the letter; name, address, telephone and mail of somebody who can answer. On request also the report, our rules for such a case, and what was done. This text is one of those rules.

## Text A: to a person

Headings and title are those that California prescribes; they do for everywhere. Plain mail, no links to a login ("open BidCad yourself"), at least 10 point.

> **Notice of Data Breach**
> {date of this notice}
>
> **What Happened?**
> On {date, or between … and …} somebody without permission {got into … / copied …}. We found out on {date}. {Only if so: We waited with this notice because the police asked us to.}
>
> **What Information Was Involved?**
> {Exactly this, for this person: your name, your mail address, your scrambled password, these drawings: …}. {What was not: We do not store your card number.}
>
> **What We Are Doing.**
> {What was stopped, what was closed, whom we told.} We ended all sessions. Your saved work {is there / is missing: …}.
>
> **What You Can Do.**
> {With passwords:} Open BidCad and choose a new password. If you used the old one anywhere else, change it there too.
> {With drawings:} Look whether {drawings} hold something that others should not know, and tell those it concerns.
> {With social security, identity or bank numbers:} Watch your accounts. You can block your credit for free at Equifax (1-888-298-0045), Experian (1-888-397-3742) and TransUnion (1-800-916-8800). {If we were the source and such a number is concerned: we pay for 12 months of protection against identity theft: …}
> Be careful with mails that speak of this. We never ask for your password.
>
> **For More Information.**
> Answer this mail or write to [FIELD: CONTACT MAIL]. {Page with news.} We tell you more when we know more.
>
> BIZZGROWTH LLC, [FIELD: COMPANY ADDRESS]

## Text B: to a company, within 3 days

> Subject: Data of your company in BidCad: please read today
>
> On {time} we learned that somebody without permission {…}. Drawings of your company are concerned: {list, or "we have to assume all"}. In them may be data of your clients.
>
> **What we know:** {…}. **What we do not know yet:** {…}. **What we did:** {…}.
>
> **What you should do now:** see whether these drawings hold data of people, above all numbers of identity documents, accounts, or health. If so, the law may oblige you to tell those people, often within 30 days. We send you what you need for that: {time, kind of access, files}.
>
> The next news comes on {day}, or earlier. Answer this mail, and a person reads it.

## Text C: to an authority

> We report a breach of security under {law}.
> Company: BIZZGROWTH LLC, Florida, [FIELD: COMPANY ADDRESS]. Who can answer: {name, telephone, mail; filled in on the day, never kept in this text}.
> What happened: {summary}. When: {from, to}. Found: {date}. Kind of data: {…}. People in your state: {number}; in all: {number}.
> Done so far: {…}. The people {were told on / will be told on} {date}; the text is attached. Offered for free: {… or nothing}.
> {Police: told on …, number of the case …}

## In BidCad itself

A line at the top for everybody affected, at the next login and until it is closed: "On {date} somebody without permission saw data of yours. **[Read what happened]**". With passwords, BidCad asks for a new one before anything else opens: in a browser they usually use right after the old one, everywhere else only by *Forgot password*, because the old one proves nothing any more ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts); designed).

## The record of the incident

One file for each, outside the repository and outside the server: times of finding, deciding and telling; what was seen; the reason for each decision, **also for deciding not to tell**; copies of all texts and lists. Keep 5 years.

## Practised once before the opening

On the test system with invented people: the first four hours, the command with and without `--new-passwords`, the list of people by state, and texts A and B up to the outbox. Then again once a year.
