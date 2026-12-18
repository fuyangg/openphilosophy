------------------------------ MODULE Batch --------------------------------
EXTENDS Naturals, Sequences, TLC, Json

VARIABLES log, receipts, completed, trace
Keys == 1..2
Cmd(k, body, delta) == [key |-> k, body |-> body, delta |-> delta]
Commands == {Cmd(1, "a", "add"), Cmd(1, "b", "add"), Cmd(1, "a", "invalid"),
             Cmd(2, "c", "add"), Cmd(2, "c", "none")}

Init ==
    /\ log = <<>>
    /\ receipts = [k \in Keys |-> 0]
    /\ completed = <<>>
    /\ trace = <<>>

\* Each successful transaction appends two changes, then optionally a status.
\* Bad evidence in the last step must roll back both changes.
Apply(c) ==
    LET start == Len(log) + 1
        prior == receipts[c.key]
        outcome == IF prior # 0 THEN
                       IF log[prior].cmd = c THEN "replay" ELSE "request_conflict"
                   ELSE IF c.delta = "invalid" THEN "invalid_input"
                   ELSE "commit"
        commit == outcome = "commit"
        changes == <<[cmd |-> c, kind |-> "observation"], [cmd |-> c, kind |-> "test"]>>
        status == IF c.delta = "add" THEN <<[cmd |-> c, kind |-> "case_status"]>> ELSE <<>>
    IN /\ log' = IF commit THEN log \o changes \o status ELSE log
       /\ receipts' = IF commit THEN [receipts EXCEPT ![c.key] = start] ELSE receipts
       /\ completed' = IF commit /\ c.delta = "add" THEN Append(completed,c.body) ELSE completed
       /\ trace' = Append(trace,[cmd |-> c, outcome |-> outcome])

Next ==
    \/ /\ Len(trace) < 3
       /\ \E c \in Commands : Apply(c)
    \/ /\ Len(trace) = 3
       /\ UNCHANGED <<log, receipts, completed, trace>>

Committed == SelectSeq(trace, LAMBDA t : t.outcome = "commit")
Updates == SelectSeq(Committed, LAMBDA t : t.cmd.delta = "add")
Atomic ==
    /\ Len(log) = 2 * Len(Committed) + Len(Updates)
    /\ \A i \in DOMAIN log : log[i].cmd.delta # "invalid"
Unique ==
    \A k \in Keys :
        {i \in DOMAIN log : log[i].cmd.key = k /\ log[i].kind = "observation"}
        = IF receipts[k] = 0 THEN {} ELSE {receipts[k]}
NoLostUpdates ==
    /\ Len(completed) = Len(Updates)
    /\ \A i \in DOMAIN completed : completed[i] = Updates[i].cmd.body
ExportTrace ==
    Len(trace) = 3 =>
        PrintT(ToJson([steps |-> trace, kinds |-> [i \in DOMAIN log |-> log[i].kind],
                       completed |-> completed]))
=============================================================================
