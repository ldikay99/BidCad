# Legal texts of BidCad

Written by us (REGLAS R-98), from what BidCad does or is designed to do. State: 2026-12-25, task P15.20a. English is the source.

| Text | For | Where it appears |
|---|---|---|
| [terms.md](terms.md) | Every customer | Public page; accepted when signing up and when paying |
| [privacy.md](privacy.md) | Everybody | Public page, linked with the word "Privacy" from the first page |
| [customer-data.md](customer-data.md) | Companies | Public page; accepted when paying |
| [acceptable-use.md](acceptable-use.md) | Every customer | Public page; accepted when signing up |
| [before-paying.md](before-paying.md) | The program | Page to pay, *Account → Membership*, mails |
| [leak.md](leak.md) | **Us only** | Not public |

**None of these texts goes online before every line of part 2 that it uses says "built".** Until then they would promise what is not there.

## 1. Fields still open

| Field | Used in | Known so far |
|---|---|---|
| `[FIELD: COMPANY ADDRESS]` | terms, privacy, before-paying, leak | The public register has one. Which address customers may see is for the owner to say |
| `[FIELD: CONTACT MAIL]` | all | An address that a person reads; `help@…` is planned (ADR-0011 §6) |
| `[FIELD: HOSTING COMPANY]`, `[FIELD: COUNTRY OF THE SERVER]` | privacy | Known to the owner, not written in the repository |
| `[FIELD: PAYMENT PROVIDER]` | privacy | P15.11 |
| `[FIELD: MAIL SERVICE]` | privacy | P15.3 chooses it, ADR-0011 §6 |
| `[FIELD: PROTECTION SERVICE]` | privacy | ADR-0011 §8 |
| `[FIELD: DATE]` | terms, privacy, customer-data, acceptable-use | The day of the opening |

**The name of the company** is filled in: **BIZZGROWTH LLC**, document number L25000099819, active, filed 2025-02-27. The register's website refuses automatic visits, so this was read from its entry as a search engine shows it, on 2026-12-25. No other Florida company of that name was found. The owner confirms it with one look at [search.sunbiz.org](https://search.sunbiz.org/Inquiry/CorporationSearch/ByName).

"BidCad" is used as the name of a product and always together with the company. Whoever does business in Florida under another name than the legal one has to register that name first ([s. 865.09](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0800-0899/0865/Sections/0865.09.html)). So bills and the account at the payment provider say "BIZZGROWTH LLC", or "BidCad by BIZZGROWTH LLC".

## 2. Every promise, and what stands behind it

"Designed" means decided in an ADR, not built. "**New**" means that no ADR has it yet: it comes from the law or from this task, and part 3 says what to build. On 2026-12-25 the server of BidCad does not exist yet in `main`, so nothing here is "built" except where it says so.

| Promise | Behind it | State |
|---|---|---|
| **Terms** | | |
| One person, one place; the page asks; the other place closes with its work saved | ADR-0009 §2, §3; P15.4, P15.6 | Designed |
| Work that could not be sent stays on that computer, locked | ADR-0009 §3.5; P15.5c | Designed. A journal without the lock is built |
| Logout after 12 hours, saved first | ADR-0009 §2.4 | Designed |
| No limit on the number of drawings | R-84, ADR-0009 §3.6 | Designed |
| Owner sees all, others their own; drawings stay with the company; owner without a seat looks and downloads, and changes nothing | R-70, R-76, R-80, ADR-0009 §4, §6; P15.10 | Designed |
| A seat to a different person once in 30 days; seats bought in between cost the days that are left | ADR-0009 §6, §7 | Designed |
| Prices; tax added and shown | R-71, ADR-0009 §7; P15.11 | Designed. Showing tax before paying: **new**, N8 |
| Renews by itself; *Stop renewal*; proof by mail | ADR-0009 §4.4, §7 | Designed as the law wants it (N2). The mails: N3 |
| Reminders 35 and 10 days before, once a year for all; new price 25 days before | – | **New**, N4, N5 |
| No refunds, and the exceptions | R-75; ADR-0009 §7: charged twice, stopped but charged, paid too late for its order | Designed. Charging only after the last day: **new**, N6 |
| 7 days after a failed payment, then open and download as DXF | R-81, ADR-0009 §4.4, §7; P15.11, P15.5d | Designed. Making DXF in the browser is built |
| Drawings of those who stopped paying are kept; 90 days' notice if that changes | No date of deletion exists in any ADR | True as designed. The notice is our conduct |
| The AI works on the open drawing, the state before it is kept, permission asked | ADR-0009 §5; P15.8, P15.9 | Designed |
| No copy outside the server | R-95, ADR-0009 §8.7 | True today |
| A choice of formats while paying | R-65, ADR-0009 §4.4 | DXF, PDF, SVG and PNG are built; DWG on the web and more in P15.14 |
| Drawing goes on without network for up to 12 hours | ADR-0009 §3.4 | Designed |
| 90 days' notice if BidCad ends; 14 days to put a breach right; 30 days to download after it | – | Conduct. The last one: the state `blocked`, ADR-0009 §4.4, N10 |
| 30 days' notice of new terms; old versions stay; version accepted is kept | ADR-0009 §7; P15.11, P15.20b | Designed since 2026-12-25 |
| **Privacy and customer data** | | |
| No selling, no advertising, no following, no AI of ours | R-61, ADR-0009 §9.2 (no scripts of others) | True as designed |
| Two cookies | ADR-0009 §1, §2.1 | Designed |
| Passwords not readable; five characters to the public list | ADR-0009 §1; P15.3 | Designed |
| No card numbers with us | ADR-0009 §7 | Designed |
| History: last 1,000 steps, every 200th before; bin 30 days, then 30 more | ADR-0009 §3.6 and S1; P15.5b | Designed |
| All other times in the table of privacy, section 2 | – | **New**, N9 |
| *My data*, *Delete my account*, *Delete the company*, gone within 60 days | ADR-0009 §6.1; P15.20b, the company P15.10 | Designed since 2026-12-25 |
| Name of an AI and what it worked on in the log; the owner sees it | ADR-0009 §5, §6 | Designed |
| Who of us may open a drawing, and that it is in the customer's log | Asked for by ADR-0009 §9.4 point 4. **The rule is privacy.md, section 4** | The rule is written; the tool is **new**, N11 |
| Notice in BidCad when the protection service reads along | ADR-0009 §8.4, ADR-0011 §8 | The switch is designed; the line on the screen is **new**, N12 |
| Two walls, encryption on the way, alarms, plan for a leak, one command to end all sessions, own security tests | ADR-0009 §4, §9.4; ADR-0011 §2 to §9; P15.12, P15.16, P15.19 | Designed. The plan is leak.md |
| Mail address changed by hand after a week | Not any more: ADR-0009 §1 lets the person change it alone, and the old address has 7 days to bring it back | **The text has to follow,** part 8 |
| Leak: companies in 3 days, people in 30 | leak.md, ADR-0011 §9 | The plan is written; the lists are **new**, N13. A new password for everybody: designed, ADR-0009 §1 |

**Taken out because nothing covers it:** a figure for availability, encryption of the files on the server, a second code at login, a way to switch the AI off, a promise of room per person, a copy outside the server.

## 3. What the program must do because of the law

In the order of how much depends on it. "Everybody" is the simple way: laws differ by state and by whether somebody is a consumer, and one strict way for all costs less than fifty.

| | What must be built | Why | Where |
|---|---|---|---|
| **N1** | **Consent that can be proven.** The text of part 1 above the button, two boxes not ticked beforehand, the one about renewal on its own. Stored: text, version, time, account, order. Kept **3 years, or 1 year after the end of the subscription if that is longer**; every other document says the same, only privacy section 2 does not yet (part 8). ADR-0009 §7 points to these texts since 2026-12-25; its earlier sentence named neither the renewal, nor its price, nor how to stop it | Federal law; California, New York, Virginia, Colorado, Massachusetts, Minnesota | P15.11, P15.20b |
| **N2** | **Stopping must be as easy as buying.** Decided so in ADR-0009 §4.4 on 2026-12-25: being logged in is enough, no password and no "usual browser". Before that it was harder than buying, and somebody at a new computer could not have stopped at all. One click, in every state of the subscription, for whoever pays, and it counts from our own note at once (ADR-0009 §7). Buying more, roles and passing on keep their protection | Colorado asks for one step after a check that only confirms who it is, **and there it also counts for companies**; Virginia counts small businesses; California, New York, Florida, Massachusetts | `permissions.json`, P15.11, P15.7 |
| **N3** | **A mail at once after paying** with terms, price, next date and how to stop; one after stopping; and after every renewal the amount and how to stop (check whether the provider's bill can say it) | The same laws; Massachusetts for monthly plans | P15.11 |
| **N4** | **Reminders before a renewal:** year: 35 and 10 days; quarter: 10 days; month and quarter: once in 12 months, 35 days before. Each with date, amount and link. That each went out is stored for 3 years. **If the first reminder of a year is not out by day 31, we get an alarm, because in Florida the renewal is then void for a consumer.** When the free mails of the day run short they go before other notices that can wait; only confirming, recovery, security and the mails of N3 have a part of their own that nobody else may use (ADR-0011 §6) | Windows: Florida 30 to 60, Colorado 25 to 40, California and New York 15 to 45, Massachusetts 5 to 30 days. 35 and 10 fit all | P15.11, P15.3 |
| **N5** | **A new price:** mail 25 days before the first charge at that price, and the reminder of 35 days names it too. If it is ever sold to consumers in New York: ask for a yes first, or give 14 days to stop with the rest paid back | California 7 to 30 days; New York at least 5 working days, at most 30 | P15.11 |
| **N6** | **Charge after the last day only.** The renewal is charged after `{last_day}` has ended, Eastern Time; stopped in time but charged all the same is given back in full (ADR-0009 §7). `give_back` there takes an **amount**, for the exceptions of terms section 7. **Still to be built in:** the hour of the charge | Follows from what we promise about stopping, and from the law on void renewals | P15.11 |
| **N7** | **My data, Delete my account, Delete the company,** as in privacy sections 6 and 7. How: ADR-0009 §6.1 | No privacy law of a state forces it at our size (part 4), but California wants the way described if there is one, and Florida and New York want data destroyed that is no longer needed | P15.20b, P15.10 |
| **N8** | **State and postal address before paying; tax and total before the button; for each state the sum of sales of the calendar year and of the last 12 months, with an alarm at 80 % of the state's limit** | Sales tax, part 5. If the provider sells in our place, it does this | P15.11 |
| **N9** | **A job that deletes after the times of privacy section 2:** logins, logs of server and proxy (30 days, no longer), mails, invitations, ended AI connections, proofs, payments | We may not keep what we say we delete; Florida and New York ask for safe disposal | P15.20b, P15.19 |
| **N10** | **Only the United States:** country and state asked when signing up and paying, others refused with a plain sentence; the seller's list checked again when it changes. And a state "blocked: download only" for an account we end: decided and in the database (`blocked`, ADR-0009 §4.4, §7), no payment lifts it | Sanctions; Europe (part 4); taxes of other countries | P15.3, P15.11 |
| **N11** | **`bidcad-server open-for-customer`** with drawing, reason and who asked: read only, 24 hours, and a line in `audit_log` that the customer sees. The log has the kind `support` for it (ADR-0009 §8.1) | Our own rule (ADR-0009 §9.4) and promise | P15.20b |
| **N12** | **A line in BidCad** for: protection service on or off; new terms or privacy text; a leak that concerns this person; choose a new password now | Promises of privacy; California, New York and Colorado on leaks | P15.7 |
| **N13** | **Lists for a leak:** `bidcad-server affected` gives people with state, mail and postal address if known, number for each state, companies and drawings. So the **state is asked at sign-up**, also from people a company invites. **A voluntary box "you may tell me by mail"**, never a condition | All authorities ask for the number in their state; New York allows mail only with this consent and forbids forcing it | P15.3, P15.20b |
| **N14** | **The page of the privacy text** can be opened without an account, linked from the first page, with its date | California, for every website that collects data of people there, whatever its size | P15.7 |
| **N15** | **18 or older** and "for work" are asked, not assumed | Contracts with minors can be undone; part 4 | P15.3, P15.11 |

**Worth doing, not forced:** encrypt the two disk files of BidCad (ADR-0011 §3.2). It costs nothing but the key at each start. It does not help against somebody inside the running machine. But if a disk is stolen or given back unwiped, most states then ask for no notice, because the data cannot be read.

**What the law does not ask of us, so nobody builds it:** a cookie banner; a "do not sell" link (we sell nothing); a right to change one's mind after buying online in the United States; a telephone number to cancel; a registration of our encryption with the government (part 4).

## 4. The law, as looked up on 2026-12-25

"Text" means that the text of the law was read, at the official source or a copy of it. "Reported" means that only accounts of others were found, because the official page could not be opened. The websites of the legislatures of California and New York refuse automatic visits; they open in a browser.

**Renewal**

| Law | What it says that concerns us | Counts for | Read |
|---|---|---|---|
| Federal, [15 U.S.C. 8403](https://www.law.cornell.edu/uscode/text/15/8403) | All important terms before the payment data; express consent before charging; a simple way to stop | "Consumers" | Text |
| Federal, [16 CFR 425](https://www.ecfr.gov/current/title-16/chapter-I/subchapter-D/part-425) | The strict rule of 2024 was struck down by a court; since 2026-02-12 the old text is back, which is about goods sent by post. A new rule is only being discussed | – | Text; history reported |
| California, [Bus. & Prof. Code 17600–17606](https://leginfo.legislature.ca.gov/faces/codes_displayText.xhtml?lawCode=BPC&division=7.&title=&part=3.&chapter=1.&article=9.) (AB 2863, since 2025-07-01) | Consent to the renewal itself, kept 3 years or 1 year after the end; stop online by button or prepared mail; 15 to 45 days before a year; yearly reminder; new price 7 to 30 days before | Personal and household use | [Text](https://files.lbr.cloud/public/2025-07/20230AB2863_93.pdf?VersionId=vnD5LqMfGILRL1FB0U4McHW2QhqIXipi) of the act in a copy |
| **Colorado, C.R.S. 6-1-732** ([SB 25-145](https://leg.colorado.gov/bills/sb25-145)) | One step to stop online; notice 25 to 40 days before each yearly renewal, for shorter ones once in 12 months | **Since 2026-02-16 every "person", so companies too** | Text of the [act](https://leg.colorado.gov/bill_files/80518/download); the [older parts](https://colorado.public.law/statutes/crs_6-1-732) in a copy |
| **Virginia, [§ 59.1-207.45](https://law.lis.virginia.gov/vacode/title59.1/chapter17.8/section59.1-207.45/) and [-207.46](https://law.lis.virginia.gov/vacode/title59.1/chapter17.8/section59.1-207.46/)** | Stopping at least as easy as starting; consent; proof that can be kept | **Small businesses too** | Text |
| New York, [GBL 527-a](https://www.nysenate.gov/legislation/laws/GBS/527-A) (since 2025-11-05) | Consent; stop as easily as agreed; 15 to 45 days before a year; new price with a yes or 14 days to leave with the rest back | Personal and household use | [Text](https://legislation.nysenate.gov/pdf/bills/2025/S3008C) of the act, Part W |
| Florida, [s. 501.165](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0500-0599/0501/Sections/0501.165.html) | Contract of 12 months or more: notice 30 to 60 days before; stop in the same way as agreed; otherwise the renewal is void | Not for people who buy for their business | Text |
| Massachusetts, [940 CMR 38.05](https://www.law.cornell.edu/regulations/massachusetts/940-CMR-38-05) | Longer than 31 days: notice 5 to 30 days before; shorter: amount and how to stop with every charge | Consumers | Text in a copy |
| Minnesota, [325G.57](https://www.revisor.mn.gov/statutes/cite/325G.57) and following | Confirmation; stop online; notice once a year | Consumers | Text |

Other states have such laws too. The way of part 3 was built from the strictest found; a list of all fifty was not made.

**Refunds.** No federal or Florida law was found that forces a refund for a paid period of an online service, if "no refunds" was said clearly before. Florida's duty to post it is about shops that sell goods ([s. 501.142](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0500-0599/0501/Sections/0501.142.html), text). The exceptions in terms section 7 are those that follow from the renewal laws, and from general contract law: whoever stops delivering cannot keep the money for what was not delivered.

**Consent on the screen.** Valid like a signature: federal [15 U.S.C. 7001](https://www.law.cornell.edu/uscode/text/15/7001), Florida [s. 668.50](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0600-0699/0668/Sections/0668.50.html) (texts). What counts is that it was the act of that person and that they can keep the text; hence the mail with the texts attached. Where a law wants something "in writing" for a consumer, extra information about paper copies is due first.

**Security and leaks**

| Law | Read |
|---|---|
| Florida [s. 501.171](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0500-0599/0501/Sections/0501.171.html): reasonable protection, safe disposal, notice within 30 days, authority from 500 on, 10 days towards the company whose data we hold; up to $500,000 for not telling | Text |
| California [Civil Code 1798.82](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1798.82.) (30 days since 2026-01-01) | Text in a [copy](https://california.public.law/codes/civil_code_section_1798.82) |
| New York GBL [899-aa](https://www.nysenate.gov/legislation/laws/GBS/899-AA) (leaks) and [899-bb](https://www.nysenate.gov/legislation/laws/GBS/899-BB) (reasonable protection, for a small business to its measure: name somebody responsible, look at the risks, test, destroy what is not needed) | Text in copies: [aa](https://newyork.public.law/laws/n.y._general_business_law_section_899-aa), [bb](https://newyork.public.law/laws/n.y._general_business_law_section_899-bb) |
| Texas [Bus. & Com. Code 521.053](https://texas.public.law/statutes/tex._bus._and_com._code_section_521.053), Colorado [6-1-716](https://colorado.public.law/statutes/crs_6-1-716) | Text in copies |
| Washington [RCW 19.255.010](https://app.leg.wa.gov/RCW/default.aspx?cite=19.255.010) | Text |
| Puerto Rico Act 111-2005, 10 days | [Reported](https://lexlint.io/l/us-pr-ley-n-m-111-de-7-de-septiembre-de-2005-seg) |

**Privacy laws of the states.** They begin far above our size, and mostly leave out people who act for their work:

| | From when on |
|---|---|
| Florida, [s. 501.702](https://www.leg.state.fl.us/statutes/index.cfm?App_mode=Display_Statute&URL=0500-0599/0501/Sections/0501.702.html) | More than 1 billion dollars a year, and more (text) |
| California, [the authority's own page](https://cppa.ca.gov/faq.html) | $26.625 million a year, or data of 100,000 people, or half the income from selling data (text). Here people at work count too |
| Texas, [541.002](https://texas.public.law/statutes/tex._bus._and_com._code_section_541.002); Nebraska alike | No number, but small businesses are left out, except that they may not sell sensitive data without consent (text; Nebraska reported) |
| The others | From 25,000 or 35,000 people in the state upwards (reported). At 1,000 customers in all, none is near |
| **California, [Bus. & Prof. Code 22575](https://california.public.law/codes/business_and_professions_code_section_22575)** | **Every website that collects data of consumers there: a privacy text with certain points.** privacy.md has them (text in a copy) |

To look at again when BidCad has 10,000 accounts.

**European Union and United Kingdom: do not sell there at first.** From the first customer on:

- the [GDPR](https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32016R0679) applies to whoever offers something to people there (Art. 3), wants a representative in the Union (Art. 27), a contract with each company (Art. 28), and a notice in 72 hours (Art. 33); the United Kingdom asks for its own;
- a private person has 14 days to go back on an online purchase, unless they gave it up in the right words ([Directive 2011/83](https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32011L0083), Art. 9 and 16), which does not go with "no refunds";
- tax is due in the country of a private buyer from the first euro for a seller without a seat in the Union ([one-stop shop](https://vat-one-stop-shop.ec.europa.eu/one-stop-shop_en));
- companies there can ask to change provider at short notice, with rules on contract and fees ([Regulation 2023/2854](https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32023R2854)).

A representative costs money every year, and one server without a copy is hard to defend under Art. 32. Not offering it there is lawful and free. That somebody from there can open our page changes nothing, as long as we do not address them.

**Export.** A program that a browser downloads can be an export. A program is under the strict rules for encryption only if security, communication or computing is its main purpose ([authority's page](https://www.bis.gov/learn-support/encryption-controls/5a002-a.1-a.5), text). BidCad's is drawing. So by our reading it is free of a licence and of registration, except towards countries and people under [sanctions](https://ofac.treasury.gov/sanctions-programs-and-country-information). Selling only in the United States takes away most of the question. Drawings under export control are kept out by the rules of use, because we do not check who among our people or at the hosting company may see them.

**Consumer or business.** Decided in the texts: **BidCad is sold for work.** Most strict laws above are then not about our customers. Not a door that is shut, though: Colorado and Virginia protect companies too, and somebody who ticks the box and is a consumer all the same keeps their rights. That is why everybody gets the strict treatment of part 3. If it were also sold for household use, three things come on top: N5 for New York, name, address **and telephone** once a year for California ([Civil Code 1789.3](https://california.public.law/codes/civil_code_section_1789.3)), and weaker limits on what we answer for.

## 5. Sales tax: what a seller in Florida must do

**Florida: nothing.** Software that is only reached or sent over the internet is no taxable thing there, according to an answer of the tax authority to another company ([TAA 16A-014](https://floridarevenue.com/TaxLaw/Documents/16A-014.pdf), 2016, text). Such an answer binds the authority only towards the one who asked. We can ask for our own, by letter.

**Other states:** we owe nothing there until we have somebody working there, or sell more than the limit. From then on we register, charge and pay it, if the state taxes software used online.

| State | Taxes online software | Limit | In our prices | Read |
|---|---|---|---|---|
| Pennsylvania | Yes (reported) | [$100,000](https://www.pa.gov/agencies/revenue/resources/tax-types-and-information/sales-use-and-hotel-occupancy-tax/online-retailers) in a calendar year, no count of sales | **34 people paying monthly, or 41 yearly** | Text of the limit |
| New York | [Yes](https://www.tax.ny.gov/pubs_and_bulls/tg_bulletins/st/computer_software.htm), where the user is | [More than $500,000 **and** more than 100 sales](https://www.tax.ny.gov/pubs_and_bulls/publications/sales/nexus.htm) in the last 4 quarters | 201 yearly | Text |
| Texas | Yes, on 80 % of the price (reported) | [$500,000](https://comptroller.texas.gov/taxes/sales/remote-sellers.php) in the last 12 months | 201 yearly | Text of the limit |
| **California** | **[Yes, from 2027-01-01](https://cdtfa.ca.gov/industry/retailers-and-purchasers-of-digital-products/), new.** Each renewal counts as a sale of that day | [$500,000](https://cdtfa.ca.gov/industry/wayfair/) in this or the last calendar year | 201 yearly | Text. The page of the limit speaks of goods; that it counts for software in the same way is our reading |
| Others | About half of all states in some form (reported) | Mostly $100,000 (reported) | As Pennsylvania | – |

What we must do: keep the state of every sale from the first day (N8), look at the sums each month, and register before the limit is passed. **An employee or a partner who works for us in another state makes us liable there from the first dollar.**

**If the payment provider sells in our place** (ADR-0011 §13: about 4 to 9 dollars more on 249), all this is its duty and not ours. Then it is the seller on the bill, sections 5 to 7 of the terms and the words before paying get one sentence more that says so, and its own rules about refunds have to be read first, because some of them give money back on their own decision.

## 6. What only the owner can decide

The texts already contain the first answer of each. Changing it is a few sentences.

1. **Only the United States at first?** (written: yes.) R-71 names one price "whatever the country", so other countries are wanted. Each has its own rules on tax, consumers and data. They can be added one at a time.
2. **Only for work, not for household use?** (written: yes.)
3. **Do we sell ourselves, or does the payment provider sell in our place?** (written: ourselves.) Ourselves is cheaper for each payment, and from about 34 customers in one state on we do its taxes. The other way costs more each time and takes that work away.

## 7. What remains uncertain

- Laws on renewal, leaks and tax change every few months. This is the state of 2026-12-25; look again right before the opening and then twice a year.
- Where the table says "reported", we did not read the law itself.
- How far a court lets us limit what we answer for when drawings are lost is not known beforehand. The surest protection is what the terms say loudly: there is no copy outside the server, download what matters. A copy outside (P15.19b) would take most of this risk away.
- New York City has a rule of its own on stopping subscriptions since October 2026 (reported, for consumers). What part 3 asks for should satisfy it; its text was not read.

## 8. Texts for customers that have to follow

Found on 2026-12-25 while the screens and the operation were decided. **The texts above count until they are changed;** they change together with the screens (P15.11), all of them before the opening. None of them was changed here.

| Text | It says | It has to say |
|---|---|---|
| All of them; the menu entry | "membership", *Account → Membership* | "subscription", *Account → Subscription*. "Membership" is that a person belongs to a company |
| [privacy](privacy.md), section 6 | The mail address is corrected by writing to us, and we wait a week | The person changes it alone; the old address gets a link that brings it back for 7 days (ADR-0009 §1) |
| [privacy](privacy.md), section 2, "What you agreed to" | As long as the membership runs, and 3 years after | 3 years, or 1 year after the end of the subscription if that is longer (N1). No reason for the longer time was found |
| [privacy](privacy.md), section 7 | The account is gone within 60 days | The same, and: what must stay keeps a number without a name; the owner of a company closes it or has it passed on first (ADR-0009 §6.1) |
| [terms](terms.md), section 4 | An owner without a seat can look but not change | And download (ADR-0009 §4.4). [customer-data](customer-data.md), section 8, promises it already |
| [terms](terms.md), section 16 | Who does not agree to new terms stops the renewal | What a person in a seat of a company does, who has nothing to stop (ADR-0009 §7) |
| [terms](terms.md), section 3; [privacy](privacy.md), section 2 | Work that could not be sent comes back when the person logs in there again | For how long. Without a time a secret of ours that got out can never be withdrawn completely (ADR-0011 §7) |
| [before-paying](before-paying.md), part 1 | "There is no second copy" | "No second copy outside it", as in terms section 10: a copy of the database is made each day on the same server (ADR-0011 §4.6). It does not bring drawings back when that server is lost |
| [privacy](privacy.md), section 4; [customer-data](customer-data.md), "Our access" | "Two people at most can enter the server" | **Count first.** The machine is shared with other products, and whoever is root there or may command its containers can enter. The number is counted on the visit of ADR-0011 §12; then either fewer people can, or the text says the true number |
