# Problems to report to others

Problems found in things other than the Gateway (Workshop, the cloud
providers sheet, Runvil's docs and so on), for the owner to pass on later.
Sessions never open issues or comments anywhere (CLAUDE.md); they add one
plain line here instead, saying what it affects. Newest last.

| # | Where | The problem | What it affects | Found |
|---|---|---|---|---|
| 1 | Workshop, nightly of 10 November | The Write and Glob tools are unfinished. | Workshop's agent can't write files or search for them with those tools. | before 2026-11-26 |
| 2 | Runvil's README | The workshop-latest link is broken. | People following the README can't download the latest Workshop. | before 2026-11-26 |
| 3 | Workshop's model picker | A removed model kept showing until Workshop was restarted. | Choosing it fails; people see models that no longer exist. | before 2026-11-26 |
| 4 | The cloud providers sheet (runvil-cloud-providers) | Groq, Baidu, Amazon Bedrock, Azure Speech, Leonardo, MiniMax, Soniox and StepFun have empty model lists, marked stale (their fetch failed and there was no earlier copy). | Their models can't be added from the Settings page; Groq can only be added by hand in the settings file. | 2026-11-26 |
| 5 | The Harness client (web search) | A code comment calls a result's `site_name` "the hostname of url", but the Gateway sends Brave's own site name when Brave gives one (decision 495, milestone 19.15). | Nothing breaks (the client accepts any text); the comment misleads anyone reading the client. | 2026-11-29 |
