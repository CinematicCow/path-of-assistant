# TLA+ models

Two design models for the Rust rewrite. `everystate` checks them. It is a
Rust TLA+ model checker, so no Java, TLC or `tla2tools.jar` is needed.

## Models

### ChatTurnFence

Promise: only the current UI generation may mutate UI state and save an
answer. A cancelled or superseded worker can never apply a late token or save
a stale final answer.

Design: `poa-app::bridge` (generation fence, bounded worker queue) and
`poa-agent::chat` (streamed tokens, one final answer per turn).

Invariants:

- `OnlyCurrentApplied`: every applied token or final came from the generation
  that was current when it applied.
- `SavedAtMostOnce`: a generation saves at most one answer.
- `InFlightBounded`: the in-flight worker set stays within the cap.
- `NoTokenAfterFinal`: no token applies after its generation saved.

### TradeRateGuard

Promise: two local processes sharing the rate state file never exceed the
per-minute check cap, never both hold a fresh lock, and persist a reservation
before sending any request. A crashed holder's stale lock can be taken over
safely.

Design: `poa-core::trade_price` (`RateGuard`, state file, lock file).

Invariants:

- `AtMostOneFreshHolder`: two processes hold the lock at once only when one
  lock is stale.
- `FreshHolderOwns`: a fresh holder is the recorded owner, so a stolen lock
  cannot be released by its old holder.
- `ReservationPersistedFirst`: a request is sent only after its reservation
  is persisted.
- `CapRespected`: no sliding window of `Window` steps holds more than
  `MaxChecks` sends.

## Bounds

`ChatTurnFence`: `MaxGen = 3`, `MaxWorkers = 2`.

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
| Trade, cap | `loaded[p] < MaxChecks` in `Reserve` | `CapRespected` |
| Trade, send | `pending[p]` in `Send` | `ReservationPersistedFirst` |
| Trade, lock | `owner = None \/ Stale` in `Acquire` | `AtMostOneFreshHolder` |

The committed specs keep every guard and pass.

## Conformance

`everystate conform` has no real run trace yet: `poa-core::trade_price` and
the chat bridge are not implemented. The models are design records, not
proofs of code.
