# Review

The reviewer is independent of the builder. A different agent or person than the one who wrote the code does the review.

There are at most 2 review rounds.

Only a reproducible bug blocks a merge. The report needs repro steps or a failing test. Style nits never block.

The pull request body must include these fields:

- `Your move`
- `Why safe or risky`
- `Proof`
- `Builder`
- `Reviewer`
- `Review round`

`Reviewer` must differ from `Builder`. `Review round` must be 1 or 2.
