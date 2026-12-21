---- MODULE Ladder ----
EXTENDS Integers

VARIABLES rung, tone, writing

vars == <<rung, tone, writing>>

Rungs == 0..3

Init ==
    /\ rung = 0
    /\ tone = FALSE
    /\ writing = FALSE

Up(r) == IF r < 3 THEN r + 1 ELSE 3
Down(r) == IF r > 0 THEN r - 1 ELSE 0

Recognise(right) ==
    /\ IF right /\ 1 > rung
         THEN rung' = Up(rung)
         ELSE IF ~right /\ 1 <= rung
           THEN rung' = Down(rung)
           ELSE rung' = rung
    /\ UNCHANGED <<tone, writing>>

Recall(right) ==
    /\ IF right /\ 2 > rung
         THEN rung' = Up(rung)
         ELSE IF ~right /\ 2 <= rung
           THEN rung' = Down(rung)
           ELSE rung' = rung
    /\ UNCHANGED <<tone, writing>>

Produce(right) ==
    /\ IF right /\ 3 > rung
         THEN rung' = Up(rung)
         ELSE IF ~right /\ 3 <= rung
           THEN rung' = Down(rung)
           ELSE rung' = rung
    /\ UNCHANGED <<tone, writing>>

Tone(right) ==
    /\ tone' = right
    /\ UNCHANGED <<rung, writing>>

Write(right) ==
    /\ writing' = right
    /\ UNCHANGED <<rung, tone>>

Seen == UNCHANGED vars

Step ==
    \/ Seen
    \/ Recognise(TRUE) \/ Recognise(FALSE)
    \/ Recall(TRUE) \/ Recall(FALSE)
    \/ Produce(TRUE) \/ Produce(FALSE)
    \/ Tone(TRUE) \/ Tone(FALSE)
    \/ Write(TRUE) \/ Write(FALSE)

Inv ==
    /\ rung \in Rungs
    /\ tone \in BOOLEAN
    /\ writing \in BOOLEAN

OneStep ==
    /\ rung' - rung <= 1
    /\ rung - rung' <= 1

Spec == Init /\ [][Step]_vars
====
