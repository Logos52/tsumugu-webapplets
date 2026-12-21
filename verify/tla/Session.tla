---- MODULE Session ----
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS N, Target, MaxMiss

VARIABLES right, misses, queue

vars == <<right, misses, queue>>

TypeOK ==
    /\ right \in [1..N -> 0..Target]
    /\ misses \in [1..N -> 0..MaxMiss]
    /\ queue \in Seq(1..N)

Unique ==
    \A i, j \in 1..Len(queue): i # j => queue[i] # queue[j]

InQueueOrMet ==
    \A i \in 1..N:
        \/ /\ right[i] = Target
           /\ i \notin {queue[k] : k \in 1..Len(queue)}
        \/ /\ right[i] < Target
           /\ i \in {queue[k] : k \in 1..Len(queue)}

Init ==
    /\ right = [i \in 1..N |-> 0]
    /\ misses = [i \in 1..N |-> 0]
    /\ queue = [i \in 1..N |-> i]

Miss ==
    /\ queue # <<>>
    /\ LET i == Head(queue)
           rest == Tail(queue)
           at == IF Len(rest) < 2 THEN Len(rest) ELSE 2
       IN /\ misses[i] < MaxMiss
          /\ misses' = [misses EXCEPT ![i] = @ + 1]
          /\ right' = right
          /\ queue' = SubSeq(rest, 1, at) \o <<i>> \o SubSeq(rest, at + 1, Len(rest))

Correct ==
    /\ queue # <<>>
    /\ LET i == Head(queue)
           rest == Tail(queue)
       IN /\ right' = [right EXCEPT ![i] = @ + 1]
          /\ misses' = misses
          /\ queue' = IF right[i] + 1 = Target THEN rest ELSE Append(rest, i)

Finished ==
    /\ queue = <<>>
    /\ UNCHANGED vars

Next == Miss \/ Correct \/ Finished

Done ==
    /\ queue = <<>>
    /\ \A i \in 1..N: right[i] = Target

Inv ==
    /\ TypeOK
    /\ Unique
    /\ InQueueOrMet
    /\ (queue = <<>> => Done)

Spec == Init /\ [][Next]_vars
====
