---- MODULE Reconcile ----
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS Max

VARIABLES old, new, out

Key == 0..2

Seqs == UNION {[1..n -> Key] : n \in 0..Max}

RECURSIVE Step(_, _, _, _)
Step(a, b, i, taken) ==
    IF i > Len(b) THEN <<>>
    ELSE
        LET k == b[i]
            found == {j \in 1..Len(a) : a[j] = k /\ j \notin taken}
            plain == {j \in 1..Len(a) : a[j] = 0 /\ j \notin taken}
            use ==
                IF k # 0
                THEN IF found = {} THEN 0 ELSE CHOOSE j \in found : \A m \in found : m <= j
                ELSE IF plain = {} THEN 0 ELSE CHOOSE j \in plain : \A m \in plain : j <= m
            rest == Step(a, b, i + 1, IF use = 0 THEN taken ELSE taken \cup {use})
        IN <<use>> \o rest

Positional(a, b) ==
    \/ /\ \A i \in 1..Len(a) : a[i] = 0
       /\ \A i \in 1..Len(b) : b[i] = 0
    \/ /\ Len(a) = Len(b)
       /\ \A i \in 1..Len(a) : a[i] = b[i]

Plan(a, b) ==
    IF Positional(a, b)
    THEN [i \in 1..Len(b) |-> IF i <= Len(a) THEN i ELSE 0]
    ELSE Step(a, b, 1, {})

Init ==
    /\ old \in Seqs
    /\ new \in Seqs
    /\ out = Plan(old, new)

Unique ==
    \A i, j \in 1..Len(out) : (out[i] # 0 /\ out[j] # 0 /\ i # j) => out[i] # out[j]

Match ==
    \A i \in 1..Len(out) :
        out[i] # 0 =>
            \/ /\ Positional(old, new)
               /\ out[i] = i
            \/ /\ ~Positional(old, new)
               /\ old[out[i]] = new[i]

Inv ==
    /\ Len(out) = Len(new)
    /\ \A i \in 1..Len(out) : out[i] \in 0..Len(old)
    /\ Unique
    /\ Match

Spec == Init /\ [][UNCHANGED <<old, new, out>>]_<<old, new, out>>
====
