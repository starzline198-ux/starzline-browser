# Contributing

Bug reports, ideas and code are all welcome.

**Reporting a bug or an idea:** open an [issue](../../issues/new/choose). For anything that could put people at risk, follow [SECURITY.md](SECURITY.md) instead.

**Changing the code**
1. For anything bigger than a small fix, open an issue first, so nobody does work that won't fit.
2. Follow "Build it yourself" in the [README](README.md). [CLAUDE.md](CLAUDE.md) is a short map of the code and its rules, and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) goes further.
3. Run the unit tests, and the app tests that cover what you changed ([docs/TESTING.md](docs/TESTING.md)). The tests use made-up profiles and never touch your own.
4. Open a pull request that says what changes for the person using it.

**Rules that don't bend**
- Websites are treated as hostile. Nothing but Starzline's own pages may talk to the program.
- No memory or speed claim without a result in `bench/results/`.
- A tab that might hold unsent typing is never suspended.
- Orb asks before it types or presses anything that matters, and that is enforced in code.
- Words in the program are plain: say what happens, without jargon.

Your contribution is shared under the project's licence, [GPL-3.0](LICENSE).
