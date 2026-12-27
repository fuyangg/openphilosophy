----------------------------- MODULE History -----------------------------
EXTENDS Naturals, Sequences, TLC, Json

CONSTANT Depth
VARIABLES history, receipts, trace, views

\* Positions stand for immutable entry IDs. Zero means no entry or no key.
\* A status cites position 1, so it can have valid, missing or foreign evidence.
Cases == 1..2
Keys == 1..2
Write(c, k, status, fail) ==
    [owner |-> c, key |-> k, status |-> status, fail |-> fail]

Commands == {
    Write(1, 0, FALSE, FALSE), Write(2, 0, FALSE, FALSE),
    Write(1, 1, FALSE, FALSE), Write(2, 1, FALSE, FALSE),
    Write(1, 1, TRUE, FALSE),  Write(1, 0, TRUE, FALSE),
    Write(2, 2, TRUE, FALSE),  Write(1, 1, TRUE, TRUE)
}

Init ==
    /\ history = <<>>
    /\ receipts = [k \in Keys |-> 0]
    /\ trace = <<>>
    /\ views = [c \in Cases |-> [latest |-> 0, newer |-> FALSE]]

\* A failure injection affects only a new receipt insert, never the payload.
Reply(w) ==
    LET old == IF w.key = 0 THEN 0 ELSE receipts[w.key]
    IN IF old # 0 THEN
           IF history[old].owner = w.owner /\ history[old].status = w.status
           THEN [code |-> "replay", id |-> old]
           ELSE [code |-> "request_conflict", id |-> 0]
       ELSE IF w.status /\ (history = <<>> \/ history[1].owner # w.owner)
           THEN [code |-> "invalid_reference", id |-> 0]
       ELSE IF w.fail THEN [code |-> "storage_error", id |-> 0]
       ELSE [code |-> "commit", id |-> Len(history) + 1]

\* SQLite serializes writers. Each step includes both the entry and receipt.
Attempt(w) ==
    LET r == Reply(w)
    IN /\ trace' = Append(trace, [cmd |-> w, reply |-> r])
       /\ history' = IF r.code = "commit" THEN Append(history, w) ELSE history
       /\ receipts' = IF r.code = "commit" /\ w.key # 0
                      THEN [receipts EXCEPT ![w.key] = r.id] ELSE receipts
       /\ views' = IF r.code # "commit" THEN views
                   ELSE IF w.status THEN
                       [views EXCEPT ![w.owner] = [latest |-> r.id, newer |-> FALSE]]
                   ELSE [views EXCEPT ![w.owner].newer = views[w.owner].latest # 0]

Next ==
    \/ /\ Len(trace) < Depth
       /\ \E w \in Commands : Attempt(w)
    \/ /\ Len(trace) = Depth
       /\ UNCHANGED <<history, receipts, trace, views>>

\* Reconstruct the committed prefix independently from the observed replies.
Committed == SelectSeq(trace, LAMBDA t : t.reply.code = "commit")
AppendOnly ==
    /\ Len(history) = Len(Committed)
    /\ \A i \in DOMAIN history :
           /\ history[i] = Committed[i].cmd
           /\ Committed[i].reply.id = i
           /\ ~history[i].fail

LocalEvidence ==
    \A i \in DOMAIN history :
        history[i].status => (i > 1 /\ history[1].owner = history[i].owner)

AtomicReceipts ==
    \A k \in Keys :
        {i \in DOMAIN history : history[i].key = k}
        = IF receipts[k] = 0 THEN {} ELSE {receipts[k]}

\* Compare the last reply with earlier commits, without consulting receipts.
RetrySafety ==
    Len(trace) > 0 =>
        LET last == trace[Len(trace)]
            prior == {i \in 1..(Len(trace)-1) :
                          /\ trace[i].reply.code = "commit"
                          /\ trace[i].cmd.key = last.cmd.key
                          /\ last.cmd.key # 0}
        IN IF prior = {} THEN last.reply.code \notin {"replay", "request_conflict"}
           ELSE \A i \in prior :
               IF trace[i].cmd = [last.cmd EXCEPT !.fail = FALSE]
               THEN last.reply = [code |-> "replay", id |-> trace[i].reply.id]
               ELSE last.reply.code = "request_conflict"

\* Read both fields from the same committed history snapshot.
View(c) ==
    LET local == {i \in DOMAIN history : history[i].owner = c}
        statuses == {i \in local : history[i].status}
        latest == IF statuses = {} THEN 0
                  ELSE CHOOSE s \in statuses : \A i \in statuses : i <= s
    IN [latest |-> latest, newer |-> latest # 0 /\ \E i \in local : i > latest]

StatusSnapshot == \A c \in Cases : views[c] = View(c)

\* -userFile captures one JSON line per complete sequence for the Rust test.
ExportTrace ==
    Len(trace) = Depth =>
        PrintT(ToJson([steps |-> trace, views |-> views]))
=============================================================================
