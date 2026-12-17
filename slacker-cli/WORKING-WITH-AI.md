# Working on slacker with an AI assistant

slacker is maintained with the help of AI, and you are welcome to use it too.
This file says how to do it so that what you send is correct and easy to review.
I recommend Anthropic's Claude: it is what slacker is developed with, and the
setup below is written for it. The rules apply to any assistant.

An AI writes code fast and explains it well. It also states things it has not
checked as if they were facts. Everything below exists to catch that before it
reaches the repository.

## 1. Give it the code, not your memory of it

An assistant that has not read the code answers from what it guesses slacker
probably does. In this project's own history that produced claims such as
"slacker already keeps a database of SONAMEs" (it does not) and "slackpkg+
resolves dependencies" (it does not). Both sounded right.

So, before asking anything about slacker:

- **Claude Code** (in your terminal, inside the repository): start it in your
  clone of slacker. It reads the files itself.
- **claude.ai**: create a Project for slacker, clone the repository into the
  conversation or upload the source tree, and add `slacker-cli/ARCHITECTURE.md`
  to the Project's files.

Then ask it to read `slacker-cli/ARCHITECTURE.md` first. It says what lives
where, which rules must not change, and what was already rejected and why.

Work on the `developing` branch: it is the current code. slacker targets the
Slackware development branch (-current); Slackware 15.0 is not supported, so do
not spend effort on it. The Rust versions are in the `rust-version` of each
`Cargo.toml` (1.89 for slacker-cli, 1.92 for slacker-gui and slacker-flatpak).

## 2. Tell it how to work

Put these in the Project instructions (claude.ai) or in a `CLAUDE.md` at the
root of your clone (Claude Code reads it at the start of every session). Adapt
the wording; keep the meaning.

```
- Read the code before answering about it; never answer about slacker from memory.
  Say "I don't know" when unsure.
- Read slacker-cli/ARCHITECTURE.md first. Check every proposal against its
  section 7 (principles, invariants, rejected ideas).
- No code until I say so. Propose ideas first, with what they change and why.
- Every change lists all behaviour changes, especially the ones I did not ask for:
  new settings, messages, files, limits, exit codes.
- Test every real change in a sandbox (a fake root with the real pkgtools, local
  file:// repositories) and look for side effects in other commands, slacker-gui,
  slacker-flatpak and scripts. Say what was tested and what was not.
- A change to code that several commands share must say which commands it
  reaches, upgrade-dist above all.
- A security check is tested with an attack (a tampered package, a bad or
  missing signature, a changed key), not only with the normal case.
- After any change, from slacker-cli/: cargo build --release --locked with no
  warnings, cargo test --release --locked,
  sh contrib/check-completion-drift.sh target/release/slacker,
  python3 contrib/gen-completions.py --check,
  bash contrib/check-yes-noninteractive.sh target/release/slacker.
  A change in slacker-gui or slacker-flatpak: build and test there too.
- Do not touch upgrade-dist, versions, NEWS or packaging. Do not add or update
  dependencies unless asked.
- No code for something nothing uses yet (a signature format, a repository
  layout, a tool no repository ships). Wait for a real case to test against.
- Signatures are checked with the external tools (gpg2, and minisign when its
  time comes), argv only, never with a crate.
- Do not commit or push. Never open, update or comment on pull requests or issues.
```

## 3. How a change should go

1. **Open an issue first** for anything beyond a small fix. Describe the problem,
   not only the solution. Ideas that break slacker's principles (it keeps no
   database of its own, pkgtools are the only truth, repository metadata is
   information, slacker does not guess, a guard warns and the user decides) will
   be declined, however they were written.
2. **Let the assistant propose before it writes.** Ask for the design: which files,
   which functions, what the user will see, what else could be affected. Read it.
   Push back. Only then say "write it".
3. **Small steps.** One change, built, tested, read by you. Then the next.
4. **Make it prove things.** When it says "this is how X works", ask it to show the
   code, the file or the command output. When it gives you a script to run, read
   it first: generated scripts fail in ordinary ways (an empty variable, a wrong
   column, a command that closes your shell).
5. **Test like a user.** Build the binary and run the real command in a sandbox,
   including the cases where nothing should happen. A passing `cargo test` is not
   enough.

   The checks above must run on the binary you just built. Called without an
   argument, `check-completion-drift.sh` checks the `slacker` on your PATH, which
   is the installed one, not yours. `check-yes-noninteractive.sh` is not
   executable; run it with `bash`. The scripts expect to be run from
   `slacker-cli/`. The GPG tests in `cargo test` use the real `gpg` (skipped if it
   is missing) and one of them waits about 10 seconds for a key to expire.

6. **Read every line yourself.** You are the author of what you send, not the AI.

## 4. Mistakes to watch for

These all happened while developing slacker with AI:

- **Answers from memory.** A confident sentence about the code with no file
  behind it. Ask "where in the code?".
- **Wrong versions.** Files delivered with an old version string (the man page
  `.TH`, `Cargo.toml`), because the assistant worked on an old copy. Check that
  its tree matches yours.
- **Changes nobody asked for.** A "small improvement" slipped into a fix, or a
  new limit, setting or message. Every one must be listed and agreed.
- **Untested helper scripts.** A shell loop that silently read an empty URL and
  reported every package as different. Make the script fail loudly when its
  input is wrong.
- **Claims about other tools.** What slackpkg, slackpkg+, pkgtools or dkms do must
  come from their source or their output, not from general knowledge.
- **Claims about slacker's own files.** "This file is used by command X" without
  the line that reads it. One such claim turned out to be wrong: the file was
  written but never read.
- **Shared code changed quietly.** A change made for one command also changed
  another (upgrade-dist), because they share a function. Nobody was told until
  later. Ask which commands call what was changed.
- **Lookups that drop part of the key.** The md5 of a package was looked up by
  its file name alone, with the directory thrown away. It worked until
  -current shipped the same file name in `slackware64/x/` and in
  `testing/`, as different builds; then 18 upgrades failed with "md5 mismatch".
  When code maps one thing to another, ask what happens if the key is not
  unique, and test that case with real data.
- **Weak security defaults.** A pinned repository whose signed list was missing
  only got a yellow warning. A sandbox test showed that a tampered package then
  installed. Now a pinned repository whose list cannot be verified is not used
  at all. An assistant that proposes "warn and continue" for a security check
  must be stopped and asked to show the attack test.

## 5. Pull requests come from people, not assistants

Please respect this. It is the one rule here that is not up for discussion.

- An AI assistant never opens, updates or comments on a pull request or issue.
  You do, from your own account, after you have read every line and tested it.
  Pull requests from bot accounts or apps are closed.
- Every commit carries your own `Signed-off-by:` line. It means you wrote or
  reviewed every line, tested it, and answer for it.
- Open an issue and discuss the change before the pull request.
- In the pull request say that you used an AI assistant and which one, list the
  behaviour changes, say what you tested and what you did not, and confirm the
  checks in section 2 pass.
- Expect questions about your code in the review. If you cannot answer them
  yourself, the pull request is closed.

None of this is extra bureaucracy for AI users: it is what every change to a
package manager needs. The assistant just makes it easy to skip, and the
rules above make it hard to. Thank you for respecting them.
