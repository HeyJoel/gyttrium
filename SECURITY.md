# Security

## Reporting a vulnerability

Please report security problems privately, through
[GitHub's private vulnerability reporting](https://github.com/HeyJoel/gyttrium/security/advisories/new),
rather than in a public issue.

Include what you found, how to reproduce it, and the version of Gyttrium and
the OS you saw it on. You'll get a reply as soon as possible, and credit in the
advisory if you'd like it.

## Supported versions

Only the latest release gets fixes. The app updates itself, so a fix reaches
users in the next release.

## What counts

Gyttrium runs git and reads files on your machine, and shows content from
repos that anyone may have written: READMEs, commit messages, file contents,
branch names. Problems worth reporting include:

- Content from a repo running script in the app, or reaching its commands.
- A repo's content or config making the app run a program or git command the
  user didn't ask for.
- Anything that lets a tampered update install.
