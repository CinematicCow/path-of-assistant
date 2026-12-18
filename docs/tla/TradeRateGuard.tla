---- MODULE TradeRateGuard ----
\* Promise: two local processes sharing the rate state file never exceed the
\* per-minute check cap, never both hold a fresh lock, and persist a
\* reservation before sending any request. A crashed holder's stale lock can
\* be taken over safely.
\*
\* Design: poa-core::trade_price (RateGuard + state file + lock file). The
\* lock file is created exclusively; a lock older than StaleAfter is taken
\* over. A live holder heartbeats the lock mtime so a long operation stays
\* fresh. The state file keeps the sent and reserved timestamps.
\*
\* Scope: one policy. The real guard tracks per-policy budgets, BUDGET_SHARE,
\* server-reported counts and blocked_until. This model checks one policy's
\* local cap only. See docs/tla/README.md.
EXTENDS Naturals, FiniteSets, Sequences

CONSTANTS Procs, MaxTime, Window, MaxChecks, StaleAfter, MaxReserved, MaxSent

None == "none"

VARIABLES now, owner, lockAt, crashed, holds, leaseAt, loaded,
          pending, saved, reserved, sent

vars == <<now, owner, lockAt, crashed, holds, leaseAt, loaded,
          pending, saved, reserved, sent>>

WindowCount(seq) ==
    Cardinality({i \in DOMAIN seq : now - seq[i] < Window})

Init ==
    /\ now = 0
    /\ owner = None
    /\ lockAt = 0
    /\ crashed = {}
    /\ holds = [p \in Procs |-> FALSE]
    /\ leaseAt = [p \in Procs |-> 0]
    /\ loaded = [p \in Procs |-> 0]
    /\ pending = [p \in Procs |-> FALSE]
    /\ saved = [p \in Procs |-> FALSE]
    /\ reserved = <<>>
    /\ sent = <<>>

\* Discrete time passes; locks age and rate windows slide.
Tick ==
    /\ now < MaxTime
    /\ now' = now + 1
    /\ UNCHANGED <<owner, lockAt, crashed, holds, leaseAt, loaded,
                   pending, saved, reserved, sent>>

Stale == owner /= None /\ now - lockAt >= StaleAfter

\* Take the lock, free or stale, and load the shared counters into the
\* local view. A second process may only enter after StaleAfter.
Acquire(p) ==
    /\ p \in Procs
    /\ p \notin crashed
    /\ ~holds[p]
    /\ owner = None \/ Stale
    /\ owner' = p
    /\ lockAt' = now
    /\ holds' = [holds EXCEPT ![p] = TRUE]
    /\ leaseAt' = [leaseAt EXCEPT ![p] = now]
    /\ loaded' = [loaded EXCEPT ![p] = WindowCount(sent)]
    /\ UNCHANGED <<now, crashed, pending, saved, reserved, sent>>

\* A live holder refreshes the lock mtime. Without this, a long operation
\* looks stale at StaleAfter and another process steals the lock.
Heartbeat(p) ==
    /\ p \in Procs
    /\ owner = p
    /\ holds[p]
    /\ p \notin crashed
    /\ lockAt' = now
    /\ leaseAt' = [leaseAt EXCEPT ![p] = now]
    /\ UNCHANGED <<now, owner, crashed, holds, loaded, pending, saved,
                   reserved, sent>>

\* Persist a reservation in the shared file if the local view allows one
\* more check. A failed save is a state_error: nothing is durable, so the
\* request must not be sent.
Reserve(p) ==
    /\ p \in Procs
    /\ owner = p
    /\ p \notin crashed
    /\ ~pending[p]
    /\ loaded[p] < MaxChecks
    /\ Len(reserved) < MaxReserved
    /\ pending' = [pending EXCEPT ![p] = TRUE]
    /\ loaded' = [loaded EXCEPT ![p] = loaded[p] + 1]
    /\ \/ \* The save succeeded: the reservation is durable.
          /\ saved' = [saved EXCEPT ![p] = TRUE]
          /\ reserved' = Append(reserved, now)
       \/ \* The save failed: state_error, and no reservation exists.
          /\ saved' = [saved EXCEPT ![p] = FALSE]
          /\ reserved' = reserved
    /\ UNCHANGED <<now, owner, lockAt, crashed, holds, leaseAt, sent>>

\* Send a request. It needs a pending reservation that is durable.
Send(p) ==
    /\ p \in Procs
    /\ owner = p
    /\ pending[p]
    /\ saved[p]
    /\ Len(sent) < MaxSent
    /\ sent' = Append(sent, now)
    /\ pending' = [pending EXCEPT ![p] = FALSE]
    /\ UNCHANGED <<now, owner, lockAt, crashed, holds, leaseAt, loaded,
                   reserved, saved>>

\* Release the lock. Only the recorded owner clears it; a worker whose lock
\* was stolen just stops believing it holds it.
Release(p) ==
    /\ p \in Procs
    /\ holds[p]
    /\ holds' = [holds EXCEPT ![p] = FALSE]
    /\ owner' = IF owner = p THEN None ELSE owner
    /\ pending' = [pending EXCEPT ![p] = FALSE]
    /\ UNCHANGED <<now, lockAt, crashed, leaseAt, loaded, saved, reserved, sent>>

\* Crash: the lock file and any pending reservation stay behind.
Crash(p) ==
    /\ p \in Procs
    /\ p \notin crashed
    /\ crashed' = crashed \cup {p}
    /\ UNCHANGED <<now, owner, lockAt, holds, leaseAt, loaded, pending,
                   saved, reserved, sent>>

Next ==
    \/ Tick
    \/ \E p \in Procs :
           Acquire(p) \/ Heartbeat(p) \/ Reserve(p) \/ Send(p)
           \/ Release(p) \/ Crash(p)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ now \in 0..MaxTime
    /\ owner \in Procs \cup {None}
    /\ lockAt \in 0..MaxTime
    /\ crashed \subseteq Procs
    /\ holds \in [Procs -> BOOLEAN]
    /\ leaseAt \in [Procs -> 0..MaxTime]
    /\ loaded \in [Procs -> 0..MaxChecks + 1]
    /\ pending \in [Procs -> BOOLEAN]
    /\ saved \in [Procs -> BOOLEAN]
    /\ reserved \in Seq(0..MaxTime)
    /\ sent \in Seq(0..MaxTime)
    /\ Len(reserved) <= MaxReserved
    /\ Len(sent) <= MaxSent

\* Two processes hold a fresh lease at once only when one lease is stale.
AtMostOneFreshHolder ==
    \A p, q \in Procs :
        p /= q /\ holds[p] /\ holds[q] =>
            now - leaseAt[p] >= StaleAfter \/ now - leaseAt[q] >= StaleAfter

\* A fresh holder is the recorded owner: a stolen lock cannot be released
\* by its old holder.
FreshHolderOwns ==
    \A p \in Procs :
        holds[p] /\ now - leaseAt[p] < StaleAfter => owner = p

\* A request is sent only after its reservation is persisted.
ReservationPersistedFirst == Len(sent) <= Len(reserved)

\* No sliding window of Window steps holds more than MaxChecks sends.
CapRespected ==
    \A t \in 0..MaxTime :
        Cardinality({i \in DOMAIN sent :
            t <= sent[i] /\ sent[i] < t + Window}) <= MaxChecks

====
