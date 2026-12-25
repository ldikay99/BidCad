# Before paying: the words on the screen and in the mails

Version 1 · these are the English source texts, word for word. `{…}` is filled in by the program.

| Name | Is |
|---|---|
| `{total}`, `{tax}`, `{state}` | What is charged today with tax, the tax in it, the state that asks for it |
| `{renewal_date}` | The day of the next charge, written out: "December 25, 2027" |
| `{last_day}` | The day before `{renewal_date}`. The renewal can be stopped until it ends, Eastern Time |
| `{next_total}` | What the renewal costs, with tax as it is today |
| `{stop_link}` | Opens *Stop renewal* (part 4), after logging in if necessary |

## Rules for the page

- The text of part 1 stands **directly above the button**, on every screen size, never behind a link, never smaller or paler than the text around it. The frame is part of the text.
- Price, tax and total are there before the button can be pressed. The state is asked before.
- Boxes are **never ticked beforehand**. The button works when both are ticked. If somebody presses it earlier, the page says which one is missing.
- Nothing on the page weakens the text: no "cancel any time, no risk", no countdown.
- The payment provider's page comes only after this one. If it has a text of its own about renewal, it must say the same.
- What was shown and ticked is stored: text, version, time, account, order.

## 1. The text above the button

**Month**

> **You pay {total} today** (one person, one month{, of which {tax} is sales tax for {state}}).
>
> **It renews by itself every month.** On {renewal_date}, and on the same day of every month after that, we charge **{next_total}** again, until you stop it.
>
> **To stop it:** *Account → Membership → Stop renewal*, on this website, until the end of {last_day} for the next charge. Or write to [FIELD: CONTACT MAIL].
>
> **There are no refunds.** The month you paid is used up to its end, also if you stop earlier.

**Quarter**

> **You pay {total} today** (one person, three months{, of which {tax} is sales tax for {state}}).
>
> **It renews by itself every three months.** On {renewal_date}, and every three months after that, we charge **{next_total}** again, until you stop it. We remind you by mail 10 days before.
>
> **To stop it:** *Account → Membership → Stop renewal*, on this website, until the end of {last_day} for the next charge. Or write to [FIELD: CONTACT MAIL].
>
> **There are no refunds.** The three months you paid are used up to their end, also if you stop earlier.

**Year**

> **You pay {total} today** (one person, one year{, of which {tax} is sales tax for {state}}).
>
> **It renews by itself every year.** On {renewal_date}, and every year after that, we charge **{next_total}** again, until you stop it. We remind you by mail 35 days and 10 days before.
>
> **To stop it:** *Account → Membership → Stop renewal*, on this website, until the end of {last_day} for the next charge. Or write to [FIELD: CONTACT MAIL].
>
> **There are no refunds.** The year you paid is used up to its end, also if you stop earlier.

**Company:** "one person" becomes "{seats} seats", and two lines are added:

> The people of your company can connect their own AI to the drawing they have open. What it reads is sent to the company of that AI. You see in the log which AI read which drawing. You cannot switch this off.
>
> The drawings belong to the company, and you, as its owner, see all of them.

**A seat in the middle of a period:**

> **You pay {total} today** for {seats} more, for the {days} days until {renewal_date}. From then on they renew together with your other seats: **{next_total}** for all {all_seats} seats, every {period}, until you stop it or give seats up. There are no refunds.

**Always, below it, in the same size:**

> **Your work is on one server of ours, and there is no second copy.** If it is destroyed, your drawings are lost. Download what matters to you.
>
> **BidCad helps to draw and calculate. A qualified professional checks and signs what is built.**

## 2. The two boxes

> ☐ **I agree that my membership renews by itself and that I am charged {next_total} every {period} until I stop it.**
>
> ☐ I buy BidCad for my work or my company, not for household use. I accept the [Terms](terms.md), the [Rules of use](acceptable-use.md) and the [Agreement on customer data](customer-data.md), and may do so for my company if I buy for one. I have been shown the [Privacy text](privacy.md).

The first box is only about renewal and is never joined with the second.

**Button:** `Pay {total}` · beside it, just as easy to see: `Not now`

## 3. When signing up (before any payment, also for people a company invites)

> ☐ I am 18 or older and accept the [Terms](terms.md) and the [Rules of use](acceptable-use.md). I have been shown the [Privacy text](privacy.md).
>
> ☐ *If you like:* If data ever gets out, you may tell me by mail. (Without this tick we write to you by post or in another way the law allows. BidCad works the same.)

The second box is voluntary, and the page may not ask for it again and again.

## 4. Stopping the renewal

The entry *Stop renewal* is on *Account → Membership*, visible without scrolling, for everybody who pays, also when a payment failed. It asks for **no password again, no usual browser, no reason and no call**.

> **Stop the renewal?**
> You will not be charged again. Everything works until the end of {last_day}. After that you can open and download your drawings, but not change them. There are no refunds for the time that is left.
> **[Stop renewal]** [Keep it]

One click on *Stop renewal* does it. No offers and no second question. Then:

> **Done. You will not be charged again.** BidCad works for you until the end of {last_day}. We have sent you a mail as proof. [Renew again]

Whoever writes a mail instead gets the same result by the next working day, counted from the day the mail arrived.

## 5. The mails

All go to whoever pays, as plain text and simple HTML, with no advertising in them.

**Right after paying**

> Subject: Your BidCad membership: what you agreed to
>
> You paid {total} on {date} for {seats_or_one_person}, for {period_text}, until the end of {last_day}.
>
> It renews by itself. On {renewal_date} we charge {next_total}, and then again every {period}, until you stop it.
> To stop it: {stop_link}, or answer this mail. You can do that until the end of {last_day}.
> There are no refunds: what you paid is used up to its end.
>
> The texts you accepted, with their versions, are attached.
> BIZZGROWTH LLC, [FIELD: COMPANY ADDRESS], [FIELD: CONTACT MAIL]

**Reminder: 35 days and 10 days before a year ends; 10 days before a quarter ends**

> Subject: BidCad renews on {renewal_date}: {next_total}
>
> Your membership ({seats_or_one_person}, one {period}) **renews by itself on {renewal_date}. We then charge {next_total}** and it runs for another {period}, unless you stop it.
> **To stop it, press here until the end of {last_day}:** {stop_link}. Or answer this mail.
> If you want to keep BidCad, you need to do nothing.
> The full terms of the renewal: {terms_link}

**Once a year for months and quarters,** 35 days before the renewal that begins another year since the start

> Subject: Your BidCad membership goes on: {next_total} every {period}
>
> You have BidCad for {seats_or_one_person} since {start_date}. It renews by itself every {period}, next on {renewal_date} for {next_total}, until you stop it.
> To stop it: {stop_link}, or answer this mail.

**After every renewal** (this can be the bill of the payment provider if it says all of this)

> Subject: BidCad renewed: {total}
>
> We charged {total} today. Your membership runs until the end of {last_day} and then renews by itself for {next_total}. To stop it: {stop_link}, or answer this mail.

**A new price, 25 days before the first renewal at that price** (the reminder of 35 days before already names the new price)

> Subject: New price for BidCad from {renewal_date}
>
> From your renewal on {renewal_date} BidCad costs {next_total} instead of {old_total} every {period}. Until then nothing changes.
> If you do not want that, stop the renewal until the end of {last_day}: {stop_link}. Or answer this mail.

**A payment failed**

> Subject: We could not charge {total} for BidCad
>
> Everything goes on until {grace_end}. After that you can open and download your drawings, but not change them, until it is paid. To put it right: {pay_link}. To stop instead: {stop_link}.

**The renewal was stopped**

> Subject: BidCad will not renew
>
> You stopped the renewal on {date}. You will not be charged again. BidCad works until the end of {last_day}. After that you can open and download your drawings. Download what matters to you.
