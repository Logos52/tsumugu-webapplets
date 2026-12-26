---- MODULE Log ----
EXTENDS Naturals, Sequences

CONSTANTS Part, Parts, Max

VARIABLES lens, first, next

vars == <<lens, first, next>>

RECURSIVE Sum(_)
Sum(s) == IF s = <<>> THEN 0 ELSE Head(s) + Sum(Tail(s))

Held == Sum(lens)

Init ==
    /\ lens = <<>>
    /\ first = 0
    /\ next = 0

Push ==
    /\ next < Max
    /\ LET full == lens # <<>> /\ lens[Len(lens)] = Part
           grown == IF lens = <<>>
                      THEN <<1>>
                      ELSE IF ~full
                        THEN [lens EXCEPT ![Len(lens)] = @ + 1]
                        ELSE lens \o <<1>>
           trimmed == IF full /\ Len(lens) = Parts THEN Tail(grown) ELSE grown
       IN /\ lens' = trimmed
          /\ first' = IF full /\ Len(lens) = Parts THEN first + Part ELSE first
          /\ next' = next + 1

Stay ==
    /\ next = Max
    /\ UNCHANGED vars

Next == Push \/ Stay

Inv ==
    /\ Len(lens) <= Parts
    /\ \A i \in 1..Len(lens) : lens[i] \in 1..Part
    /\ Held = next - first
    /\ first <= next
    /\ next - first <= Part * Parts
    /\ (next >= Part * (Parts - 1)) => Held >= Part * (Parts - 1)
    /\ first % Part = 0
    /\ (next <= Part * Parts) => first = 0
    /\ (next > Part * Parts) => first = ((next - 1) \div Part - (Parts - 1)) * Part

Spec == Init /\ [][Next]_vars
====
