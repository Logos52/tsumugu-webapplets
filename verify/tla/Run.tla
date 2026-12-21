---- MODULE Run ----
EXTENDS Naturals

CONSTANTS N

VARIABLES stage, marks

vars == <<stage, marks>>

Stages == {"Idle", "Ask", "Told", "Done"}

Init ==
    /\ stage = "Idle"
    /\ marks = 0

Start ==
    /\ stage = "Idle"
    /\ stage' = IF N = 0 THEN "Done" ELSE "Ask"
    /\ marks' = 0

Judge ==
    /\ stage = "Ask"
    /\ marks < N
    /\ marks' = marks + 1
    /\ stage' = "Told"

Advance ==
    /\ stage = "Told"
    /\ IF marks < N
         THEN /\ stage' = "Ask"
              /\ marks' = marks
         ELSE /\ stage' = "Done"
              /\ marks' = marks

StayDone ==
    /\ stage = "Done"
    /\ UNCHANGED vars

Step == Start \/ Judge \/ Advance \/ StayDone

Inv ==
    /\ stage \in Stages
    /\ marks \in 0..N
    /\ stage = "Idle" => marks = 0
    /\ stage = "Ask" => N > 0 /\ marks < N
    /\ stage = "Told" => marks >= 1
    /\ stage = "Done" => marks = N

Live ==
    \/ stage = "Idle"
    \/ stage = "Ask" /\ marks < N
    \/ stage = "Told"
    \/ stage = "Done"

Spec == Init /\ [][Step]_vars
====
