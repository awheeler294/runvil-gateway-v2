# Clean-room and source-access rules

These rules come from gateway-v2's clean-room rewrite and are kept here for
later re-use. They should be ignored unless the model has been specifically 
instructed to use them.

When active, these rules are binding for every session in this repository.

The rest of the rules are in [AGENTS.md](AGENTS.md) and [process.md](process.md).

## What you may read

- Allowed: C:\Users\cleanroom\Documents\gateway-spec, this repo, the owner's
  design gist (https://gist.github.com/cprevatte/f57166942926204739650e1d0d6c20c8),
  Workshop's code (cppalliance/runvil-workshop), and, only where the spec
  says so (R-4, 2026-11-21): the Harness client and its tests (R-31 to
  R-33), the cloud model sheet's schema in cppalliance/runvil-cloud-providers
  (R-69) and the speech runtime's download (R-53). Other runvil repos only
  through their GitHub issues (below).
- GitHub access on this laptop is limited on purpose (the owner,
  2026-11-22): the cleanroom account reaches only gateway-spec and
  gateway-v2. Never ask the owner to sign GitHub in here (their normal
  account can see repos you must never read). Read the allowed repos above
  only where they can be read anonymously; where Workshop's code can't be,
  rely on COMPATIBILITY.md, and add anything you can't confirm to
  SPEC-QUESTIONS.md.
- Chromium's public source code (the owner's OK, 2026-11-19), only to
  solve the Chrome blank-password check in KNOWN-PROBLEMS.md.
- Brave Search API's public documentation pages that the spec links (the
  owner's OK, 2026-11-26, decision 512), only for the field names in
  Brave's search answers and error bodies; and Brave's one documentation
  page describing each web result's fields (the owner's OK, 2026-11-27,
  decision 531), only for the age and site-name field names.
- Cloudflare's public `cloudflared` release page and its quick-tunnel
  documentation (the owner's OK, 2026-11-27, decision 617), only for the
  download's file names, its published checksum and the line that reports
  the public address.
- whisper.cpp's public sample recording `samples/jfk.wav` (the owner's OK,
  2026-11-29, decision 625), from github.com/ggml-org/whisper.cpp at
  release b4938, for tests only: the real-speech check fetches it into a
  temporary folder that is deleted afterwards. Nothing else of that repo.
- llama.cpp's public header file `ggml-backend.h` (the owner's OK,
  2026-12-04), from github.com/ggml-org/llama.cpp at the release the
  Gateway uses, only for the functions the Vulkan reading (S-12.5) calls;
  and, only if that file does not name the Vulkan library's own entry
  function, that library's public header `ggml-vulkan.h`, for that one
  purpose (the owner's OK, 2026-12-04). Nothing else of llama.cpp's source.
- In the public repo github.com/cppalliance/tools-public, folder
  exhibits/what-to-steal, only these three reports (the owner's OK,
  2026-11-19): the UI-stack report, the single-crate SPA servers report and
  the server-delivered UI report. Not the outside projects they mention;
  never copy Workshop's code from them.
- Start fresh: do not read or use the existing Gateway
  (cppalliance/runvil-gateway): not its code, layout, settings files or
  conventions. Design everything new. To learn how Workshop connects, use
  COMPATIBILITY.md and Workshop's own code (cppalliance/runvil-workshop).
  If those leave a gap, stop and ask the owner; do not look at the old
  Gateway. A later sprint may compare against it, only when the owner says so.
- The one exception to start fresh (the owner, 2026-11-26; spec D-153,
  R-95): for dictation (feature 32) only, you may read and port exactly the
  paths listed in R-95, from cppalliance/runvil-gateway at commit
  52fd92dbf53d3f5f513ceb8cb05ddfd51de1688d, and nothing else from the old
  Gateway. Read nothing before dictation starts. When it starts, before
  reading any other file: list every file outside those paths that the
  R-95 code names or depends on, and ask the owner before reading any of
  them. Record every file read, with the commit, in OLD-GATEWAY-READS.md.
  The local copy of those files, C:\Users\cleanroom\Documents\old-gateway-r95,
  is kept (the owner, 2026-11-30): never delete it.
- GitHub issues (the owner's OK, 2026-11-21), to check old bugs against the
  new Gateway: the issues, open and closed, of cppalliance/runvil-gateway
  and of the other public cppalliance repos whose names start with "runvil"
  (not runvil-design). Read only what each bug was: its title, description
  and the comments describing the problem. Never open linked pull requests,
  commits, code or fixes, and never use the old Gateway's code; the
  start-fresh rule still applies. Skip anything about Unsloth Studio or a
  proof of concept. Never comment, react or open anything on any repo.
  A test made from an issue names the spec ID it checks and gives the
  issue's address in a comment (R-93). Where an issue expects something the
  documents describe differently, the documents win; where they say
  nothing, ask the owner and build nothing extra.
- Problems found in other things (Workshop, the cloud providers sheet,
  Runvil's docs and so on) go into REPORT-TO-OTHERS.md, one plain line
  each with what it affects, for the owner to pass on (the owner,
  2026-11-26). Never report them yourself.
- Never read: gateway-poc, Unsloth Studio's code, repos, install or data
  files, any assessment by Vinnie, the runvil-design repo, any `.unsloth` or
  `.studio_links` folder.

## Repository interaction

- Never open issues, pull requests or comments on any repo.
