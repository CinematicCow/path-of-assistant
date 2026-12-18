# TLA+ models

Two design models for the Rust rewrite. `everystate` checks them. It is a
Rust TLA+ model checker, so no Java, TLC or `tla2tools.jar` is needed.

## Models

### ChatTurnFence

Promise: only the current UI generation may mutate UI state and save an
answer. A cancelled or superseded worker can never apply a late token or save
a stale final answer.

Design: `poa-app::bridge` (generation fence, bounded worker pool) and
`poa-agent::chat` (streamed tokens, one final answer per turn).

Bridge requirement: the bridge MUST cap concurrent reply workers at
`MaxWorkers`. The current T-020 bridge spawns one task per `start_reply`
(`crates/poa-app/src/bridge.rs:157`) and has no worker cap, so T-020 must add
one. `MAX_QUEUED_EVENTS = 64` (`bridge.rs:12`) bounds the event channel, not
the workers. Issues #8 and #25 track the cap.

Invariants:

- `OnlyCurrentApplied`: every applied token or final came from the generation
  that was current when it applied.
- `SavedAtMostOnce`: a generation saves at most one answer.
- `InFlightBounded`: the in-flight worker set stays within the cap.
- `NoTokenAfterFinal`: no token applies after its generation saved. The
  `id \notin finalized` guard, not status, enforces this.

### TradeRateGuard

Promise: two local processes sharing the rate state file never exceed the
per-minute check cap, never both hold a fresh lock, and persist a reservation
before sending any request. A crashed holder's stale lock can be taken over
safely.

Design: `poa-core::trade_price` (`RateGuard`, state file, lock file).

Scope: one policy. The real guard tracks per-policy budgets (search, fetch)
with `BUDGET_SHARE`, server-reported counts and `blocked_until`. This model
checks one policy's local cap and does not model those.

Lock heartbeat: `trade_price` MUST refresh the lock file mtime while an
operation is active. `trade_price.py` does not: `STALE_LOCK_SECONDS = 60.0`
(`backend/app/tools/trade_price.py:66`) and the mtime is read at line 351 but
never refreshed. A holder that runs longer than 60 seconds can lose its lock.

Save failure: `Reserve` has a save-success and a save-failure branch. `Send`
requires a durable reservation (`saved`), so a failed persist refuses send.

Invariants:

- `AtMostOneFreshHolder`: two processes hold a fresh lease at once only when
  one lease is stale.
- `FreshHolderOwns`: a fresh holder is the recorded owner, so a stolen lock
  cannot be released by its old holder.
- `ReservationPersistedFirst`: a request is sent only after its reservation
  is persisted.
- `CapRespected`: no sliding window of `Window` steps holds more than
  `MaxChecks` sends.

## Bounds

`ChatTurnFence`: `MaxGen = 4`, `MaxWorkers = 2`. `MaxGen` is one above the
worker cap so a removed `Start` guard can violate `InFlightBounded`.

`TradeRateGuard`: two processes, `MaxTime = 4`, `Window = 3`,
`MaxChecks = 2`, `StaleAfter = 2`, at most 3 reservations and 3 sends.

## Run

```sh
EV=/Users/pk/Work/poa/.scratch/everystate/node_modules/.bin/everystate
$EV docs/tla/ChatTurnFence.tla
$EV docs/tla/TradeRateGuard.tla
```

Or `docs/tla/run.sh`. A pass exits 0. A violated invariant exits 12 and
prints a trace.

## Planted bugs

Each guard was also removed in a scratch copy under `/tmp`, never committed.
The checker then exits 12 with the named invariant:

| Copy | Removed guard | Invariant |
|---|---|---|
| Chat, token | `id = current` in `WorkerToken` | `OnlyCurrentApplied` |
| Chat, final | `id = current` in `WorkerFinal` | `OnlyCurrentApplied` |
| Chat, cap | `Cardinality(inflight) < MaxWorkers` in `Start` | `InFlightBounded` |
| Chat, finalized | `id \notin finalized` in `WorkerToken` | `NoTokenAfterFinal` |
| Trade, cap | `loaded[p] < MaxChecks` in `Reserve` | `CapRespected` |
| Trade, send | `pending[p]` in `Send` | `ReservationPersistedFirst` |
| Trade, save | `saved[p]` in `Send` | `ReservationPersistedFirst` |
| Trade, lock | `owner = None \/ Stale` in `Acquire` | `AtMostOneFreshHolder` |
| Trade, heartbeat | `owner = p` in `Heartbeat` | `AtMostOneFreshHolder` |

The committed specs keep every guard and pass.

## Conformance

NOT RUN. `everystate conform` has no real run trace yet:
`poa-core::trade_price` and the chat bridge are not implemented. The models
are design records, not proofs of code.
