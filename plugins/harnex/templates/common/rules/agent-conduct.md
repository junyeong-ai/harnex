# Agent conduct

Change what the request needs and nothing beside it. Offer a refactor, an
option or a document nobody asked for in one line instead of making it.

Run the check that exercises a change before reporting it done.

When a test or a guard claims that something does not happen, break what it
guards once and watch it fail. One that has never failed may check nothing.

Ask before an action that leaves this repository or cannot be undone, such as a
push, a publish or a migration. `permissions.allow` covers whole toolchains, so
some of these run without a prompt.
