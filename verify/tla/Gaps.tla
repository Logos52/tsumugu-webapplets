---- MODULE Gaps ----
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Gaps, Words

VARIABLES fill, active

vars == <<fill, active>>

Empty == 0
Slots == 1..Gaps
Bank == 1..Words

Used(w) == \E g \in Slots : fill[g] = w

NextOpen(f, from) ==
    LET wrapped == [i \in Slots |-> ((from + i - 2) % Gaps) + 1]
        opens == {i \in Slots : f[i] = Empty}
    IN IF opens = {} THEN from ELSE CHOOSE g \in opens : \A h \in opens : wrapped[g] <= wrapped[h]

Init ==
    /\ fill = [g \in Slots |-> Empty]
    /\ active = 1

Place(w) ==
    /\ w \in Bank
    /\ ~Used(w)
    /\ fill' = [fill EXCEPT ![active] = w]
    /\ active' = NextOpen(fill', active)

Drop(g, w) ==
    /\ g \in Slots
    /\ w \in Bank
    /\ fill' = [i \in Slots |-> IF i = g THEN w ELSE IF fill[i] = w THEN Empty ELSE fill[i]]
    /\ active' = NextOpen(fill', g)

Clear(g) ==
    /\ g \in Slots
    /\ fill' = [fill EXCEPT ![g] = Empty]
    /\ active' = g

Out(w) ==
    /\ w \in Bank
    /\ fill' = [i \in Slots |-> IF fill[i] = w THEN Empty ELSE fill[i]]
    /\ active' = NextOpen(fill', active)

StayFull ==
    /\ \A g \in Slots : fill[g] # Empty
    /\ UNCHANGED vars

Step ==
    \/ \E w \in Bank : Place(w)
    \/ \E g \in Slots : \E w \in Bank : Drop(g, w)
    \/ \E g \in Slots : Clear(g)
    \/ \E w \in Bank : Out(w)
    \/ StayFull

Inv ==
    /\ active \in Slots
    /\ \A g \in Slots : fill[g] \in 0..Words
    /\ \A w \in Bank : Cardinality({g \in Slots : fill[g] = w}) <= 1

Spec == Init /\ [][Step]_vars
====
