# How AI was used

Pace was built during Stellar Hacks: Full Orbit (14 to 30 December 2026) with Claude Code.

| Part | Who |
| --- | --- |
| Choosing the problem, the name and the direction, and deciding what to publish | Us |
| Contracts, scripts, page, tests and most of this text | Written by Claude Code under our direction |
| Finding the attacks in [docs/ATTACKS.md](docs/ATTACKS.md) | Claude Code, asked to break its own work |
| The video | Script and edit by Claude Code, from real screens of the page. The voice is computer generated (ElevenLabs) |
| Kochi prices | Our own log, collected before the event |
| Ukraine prices | World Food Programme, via HDX |

Nothing in Pace itself uses AI. No model sets a price, an amount or a verdict: those come
from the two contracts, and `npm run verify` recomputes them with plain arithmetic.

Because an AI wrote most of the code, we did not take its word for it:

- every number on chain is recomputed by a second implementation,
- random histories check the contract's money after every step,
- mutation testing checks the tests,
- an attack script runs against real testnet contracts,
- sources are quoted word for word, with the page.
