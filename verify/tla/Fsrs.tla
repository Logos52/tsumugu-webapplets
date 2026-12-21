---- MODULE Fsrs ----
EXTENDS Integers

CONSTANTS SMin, SMax, DMin, DMax, MaxDays, Steps

VARIABLES state, stability, difficulty, due, last, now, step

vars == <<state, stability, difficulty, due, last, now, step>>

States == {"New", "Learning", "Review", "Relearning"}
Ratings == 1..4

ClampS(s) == IF s < SMin THEN SMin ELSE IF s > SMax THEN SMax ELSE s
ClampD(d) == IF d < DMin THEN DMin ELSE IF d > DMax THEN DMax ELSE d

Init ==
    /\ state = "New"
    /\ stability = 0
    /\ difficulty = 0
    /\ due = 0
    /\ last = 0
    /\ now = 0
    /\ step = 0

Answer(r) ==
    /\ step < Steps
    /\ r \in Ratings
    /\ last' = now
    /\ stability' = ClampS(IF state = "New" THEN r ELSE stability + r - 2)
    /\ difficulty' = ClampD(IF state = "New" THEN 11 - r ELSE difficulty + 3 - r)
    /\ due' = now + (IF r = 1 THEN 1 ELSE MaxDays)
    /\ state' = IF r = 4 \/ (state = "Review" /\ r # 1)
                  THEN "Review"
                  ELSE IF r = 1 /\ state \in {"Review", "Relearning"}
                    THEN "Relearning"
                    ELSE "Learning"
    /\ now' = due'
    /\ step' = step + 1

Stay ==
    /\ step = Steps
    /\ UNCHANGED vars

Next == (\E r \in Ratings : Answer(r)) \/ Stay

Inv ==
    /\ state \in States
    /\ stability \in 0..SMax
    /\ difficulty \in 0..DMax
    /\ due >= last
    /\ last >= 0
    /\ now >= 0
    /\ step \in 0..Steps
    /\ state = "New" => stability = 0 /\ difficulty = 0
    /\ state # "New" => stability \in SMin..SMax /\ difficulty \in DMin..DMax
    /\ state # "New" => due > last
    /\ due - last <= MaxDays

Spec == Init /\ [][Next]_vars
====
