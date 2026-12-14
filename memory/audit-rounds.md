# Audit rounds

One line per `tectora-review` round, newest last, written in step 5 of the
skill. Format:
`- YYYY-MM-DD <run> <commit>: <n> rule violations confirmed, <n> spec gaps queued, <n> findings rejected`

A falling first number means the rounds converge. A round with only gaps and
rejections means: stop auditing, decide the gaps (`docs/spec/README.md`).
