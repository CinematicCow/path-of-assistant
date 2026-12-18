---- MODULE ChatTurnFence ----
\* Promise: only the current UI generation may mutate UI state and save an
\* answer. A cancelled or superseded worker can never apply a late token or
\* save a stale final answer.
\*
\* Design: poa-app::bridge (generation fence, bounded worker pool) and
\* poa-agent::chat (streamed tokens, one final answer per turn).
\*
\* The bridge MUST cap concurrent reply workers at MaxWorkers. It spawns one
\* task per start_reply today, so the cap is still missing (issues #8, #25).
\* MAX_QUEUED_EVENTS bounds the event channel, not the workers.
EXTENDS Naturals, FiniteSets

CONSTANTS MaxGen, MaxWorkers

Gens == 1..MaxGen
Statuses == {"Idle", "Streaming"}

VARIABLES current, status, inflight, savedCount, finalized,
          lastApplyId, lastApplyCurrent, tokensAfterFinal

vars == <<current, status, inflight, savedCount, finalized,
          lastApplyId, lastApplyCurrent, tokensAfterFinal>>

Init ==
    /\ current = 1
    /\ status = "Idle"
    /\ inflight = {}
    /\ savedCount = [g \in Gens |-> 0]
    /\ finalized = {}
    /\ lastApplyId = 0
    /\ lastApplyCurrent = 1
    /\ tokensAfterFinal = {}

\* UI starts a turn: new generation, new worker, streaming. The previous
\* worker stays in flight until it reports Done, so the worker cap is the
\* only bound on the pool.
Start ==
    /\ current < MaxGen
    /\ Cardinality(inflight) < MaxWorkers
    /\ current' = current + 1
    /\ inflight' = inflight \cup {current + 1}
    /\ status' = "Streaming"
    /\ UNCHANGED <<savedCount, finalized, lastApplyId, lastApplyCurrent,
                   tokensAfterFinal>>

\* UI cancels: the bridge always advances the generation, even while idle.
\* The old worker keeps running until it reports Done.
Cancel ==
    /\ current < MaxGen
    /\ current' = current + 1
    /\ status' = "Idle"
    /\ UNCHANGED <<inflight, savedCount, finalized, lastApplyId,
                   lastApplyCurrent, tokensAfterFinal>>

\* A worker token applies only when its id is current and has not saved.
\* The finalized check, not status, stops a late token; otherwise the
\* invariant would hold by construction. A dropped token changes nothing.
WorkerToken(id) ==
    /\ id \in inflight
    /\ id = current
    /\ id \notin finalized
    /\ lastApplyId' = id
    /\ lastApplyCurrent' = current
    /\ tokensAfterFinal' = tokensAfterFinal \cup ({id} \cap finalized)
    /\ UNCHANGED <<current, status, inflight, savedCount, finalized>>

\* The final answer saves exactly once for the current generation.
WorkerFinal(id) ==
    /\ id \in inflight
    /\ id = current
    /\ status = "Streaming"
    /\ savedCount' = [savedCount EXCEPT ![id] = @ + 1]
    /\ finalized' = finalized \cup {id}
    /\ lastApplyId' = id
    /\ lastApplyCurrent' = current
    /\ status' = "Idle"
    /\ UNCHANGED <<current, inflight, tokensAfterFinal>>

\* The worker left the pool: its late events can no longer arrive.
WorkerDone(id) ==
    /\ id \in inflight
    /\ inflight' = inflight \ {id}
    /\ UNCHANGED <<current, status, savedCount, finalized, lastApplyId,
                   lastApplyCurrent, tokensAfterFinal>>

Next ==
    \/ Start
    \/ Cancel
    \/ \E id \in Gens : WorkerToken(id) \/ WorkerFinal(id) \/ WorkerDone(id)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ current \in Gens
    /\ status \in Statuses
    /\ inflight \subseteq Gens
    /\ savedCount \in [Gens -> 0..2]
    /\ finalized \subseteq Gens
    /\ lastApplyId \in 0..MaxGen
    /\ lastApplyCurrent \in Gens
    /\ tokensAfterFinal \subseteq Gens

\* Every applied token or final came from the generation that was current
\* when it applied.
OnlyCurrentApplied == lastApplyId = 0 \/ lastApplyId = lastApplyCurrent

\* A generation saves at most one answer.
SavedAtMostOnce == \A g \in Gens : savedCount[g] <= 1

\* The in-flight set never grows past the bridge worker cap.
InFlightBounded == Cardinality(inflight) <= MaxWorkers

\* No token applies after its generation saved the final answer.
NoTokenAfterFinal == tokensAfterFinal = {}

====
