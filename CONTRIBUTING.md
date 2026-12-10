# Contributing to Bios

Bios is open source, and changes from other people are welcome. `AGENTS.md` is the rulebook for
the code itself — how crates are layered, how a command is added, what has to pass before a
change is done. This file covers one thing only: the terms your contribution arrives under.

## Sign off what you send

Bios uses the **Developer Certificate of Origin**, the same mechanism the Linux kernel uses. It
is not a contract and there is nothing to post or sign. You add one line to each commit:

```
Signed-off-by: Your Name <you@example.com>
```

`git commit -s` writes it for you, using your `user.name` and `user.email`. To sign off work you
have already committed, `git rebase --signoff main` adds it to each commit on your branch.

That line says you wrote the change, or otherwise have the right to send it, and that you are
happy for it to be published under the project's licence. The full text is below.

## Your licence, and ours

Bios is **MIT OR Apache-2.0**: whoever uses it chooses either. What you contribute is published
on those same terms, and **you keep the copyright in your own work.** Nothing here assigns it to
anyone or asks you to give it up.

You own what you wrote. The project may publish it under its licence. That is the whole of it.

## What this does not cover

Bios does not ask contributors to sign a Contributor Licence Agreement today. A CLA grants a
project broader rights than a sign-off does — commonly the right to relicense — and that is a
thing to ask for when there is a reason, not by default. If that ever changes it will be a
decision taken in the open, and it will not apply backwards to work already contributed.

## Dependencies

Bios is distributed as programs other people run, so every crate underneath it has to be one
Bios may ship. `deny.toml` holds the licence allowlist, the named exceptions beyond it, and the
only three git origins Bios builds from. `cargo xtask licences` checks a change against all of
it and regenerates `THIRD-PARTY.md`, which credits what Bios is built from.

If a dependency you want to add fails that check, say so in the pull request rather than editing
the policy to fit. Whether Bios may ship a licence is a decision for the project, and house rule
9 makes it one to stop and ask about.

---

## Developer Certificate of Origin 1.1

By making a contribution to this project, I certify that:

1. The contribution was created in whole or in part by me and I have the right to submit it
   under the open source licence indicated in the file; or
2. The contribution is based upon previous work that, to the best of my knowledge, is covered
   under an appropriate open source licence and I have the right under that licence to submit
   that work with modifications, whether created in whole or in part by me, under the same open
   source licence (unless I am permitted to submit under a different licence), as indicated in
   the file; or
3. The contribution was provided directly to me by some other person who certified (1), (2) or
   (3) and I have not modified it.
4. I understand and agree that this project and the contribution are public and that a record of
   the contribution (including all personal information I submit with it, including my sign-off)
   is maintained indefinitely and may be redistributed consistent with this project or the open
   source licence(s) involved.

*The Developer Certificate of Origin is © 2004, 2006 The Linux Foundation and its contributors,
and is licensed under a Creative Commons Attribution-ShareAlike 2.5 License.*
