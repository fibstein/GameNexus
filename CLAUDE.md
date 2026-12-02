# Game Control Center — agent rules

Source of truth: `docs/Game_Control_Center_Project_Spec.md` (Rev 2.1). Read it before working.

- Implement only the requested phase; stop at the phase gate. Do not start the next phase without user review.
- Explanations to the user in Turkish; code, identifiers, comments and docs in English.
- Minimal focused changes. No speculative abstractions, no unused folders, no unnecessary dependencies.
- Never fabricate integrations, performance numbers, FPS estimates or test results. Keep measured / estimated / unknown separate; missing data is `null`, never `0`.
- Default deny: no system, display, power, process or game-config mutation without the central policy guard and explicit per-action consent. Never auto-enable optimization.
- Main app runs unelevated. No kernel drivers, DLL injection, memory access or anti-cheat interaction.
- Verify native APIs and CLI arguments against official docs for the pinned version.
- Ask for approval before real system changes and before major architecture changes.
- Destructive tests only on disposable fixtures, never on real user data.
- After each task report: implemented features, modified files, decisions, tests with actual output (passed / failed / skipped / not tested), limitations, risks, next step.

## Environment notes
- Development happens partly in a Linux container: Windows-only code is checked with `cargo check --target x86_64-pc-windows-gnu` and validated on the Windows CI runner or on the user's machine. Report anything not run on real Windows as NOT TESTED.
