# Page parts the remaining roadmap needs that your mock does not have

**Decision 479 (2026-11-26):** endpoints live on the Remote page (written
below as "Remote > Endpoints"); Model folders live under Local; Settings
holds System, Engines, Secrets, Security, Gateway and API. Profiles and Logs
are their own menu items. The API section needs a sketch first.

Written 2026-11-23 (sprint 14) for your review. It lists every screen, menu
item or control that the features still to come need on the Settings page
and that your mock (promptforge_gateway_ui.html) does not show. Each one
gets a sketch and your OK before it is built (your rule of 2026-11-21).

Sources: the order in ROADMAP-ORDER.md, what each feature holds in
ROADMAP-MENU.md, and what the page must show in SPEC.md section 20 (and the
sections it points to). Features are in roadmap order. "(sketch approved)"
marks the ones you already approved.

Already built from sketches you approved, so not listed again: the llama.cpp
section in Settings, "Show in Explorer", and cache sizes with Clear
(sketches/llama-cpp.html and sketches/models-on-computer.html, decision 280).

## Models already on the computer (what is left)

**22, models already on the computer**
- Settings > System, "Model folders": the scan folders with their status and model count, add by typing, by a suggested-folder chip or by a folder window, "include subfolders", remove (S-20.41). (sketch approved)

## Online models

**37a, the complete admin API, core**
- Nothing new on the page of its own. Its page parts (the revision sent with every change, and the "settings changed since you opened this" message) are part of the bar in 34a.

**25, Hugging Face token, gated and private models**
- Nothing new on the page of its own. The token's row comes with Secrets (35), and the "Gated" and "Private" badges with 36.

**38b, docs made from the code, second part**
- A new page at `/docs`: the API reference with a filter box, and the settings reference (E-2.4). Opened in its own browser tab.
- Settings > About: an "API reference" link that opens `/docs`, in a browser only (E-2.4; it waits for About in 35).

**29a-1, 29a-2, 29a-3, online providers (OpenAI-style, then Anthropic, then Gemini)**
- Nothing new on the page of their own; the Remote page parts are 34a's. Each later part adds its providers to the providers list.

**34a, the Remote page, with the "changes not applied" bar**
- The "changes not applied" bar on every screen, with the count, Review, Apply and Revert (S-20.21). (sketched: sketches/changes-not-applied-bar.html, waiting for your OK)
- The review list under the bar: each change's value now and after, when it takes effect, keys shown only as "(new key)", "(removed)" or "(unchanged)", and the restart line (S-20.21, S-2.8).
- "Applying…" while an apply runs, the green "Settings applied" notice, and the red messages when an apply is refused (a failed check, the file edited by hand, a failed write) (S-20.21, S-2.9, E-1.3). (in the same sketch)
- Revert's question in the page's own panel (S-20.21). (in the same sketch)
- The restart notice that stays until the page is reopened (S-20.21). (in the same sketch)
- The message "The settings changed since you opened this. Check your change and save again." when someone else changed the settings first (S-20.21).
- Local and Remote as two separate rail items, instead of the mock's Model hub with two tabs (S-20.7, decision D-103).
- Add a model, Remote: "Loading the cloud model sheet…" while the sheet is still downloading (S-20.19).
- Add a model, Remote: the message when there is no sheet, with Refresh, and the red notice when a Refresh fails (S-20.19).
- Add a model, Remote: only OpenAI-style providers listed until 29a-2 and 29a-3 (decision 401); how the others are left out (hidden, or shown greyed) is not in the mock.
- A provider's panel: Connect and "＋ Add selected" stage the change instead of connecting at once; the change shows in the bar, and "✓ Added" and "✓ Key set" appear only after Apply (S-20.20).
- A provider's panel: refusals shown in the key box or as a notice, for example a model the sheet gives no context size for (S-20.20).
- A provider's panel: "Remove" asks first in the page's own panel (S-20.20; the mock removes at once).
- Possibly a box to type a model's context size when the sheet gives none: S-16.32 allows the owner to give one, but S-20.20 gives the page no such box. A question for you before any sketch.
- Remote > Endpoints: the connections in use, each with its id, kind, address, key chip and hint, and its models; "Remove" (asks first, staged) and "＋ Add" (opens the providers list) (S-20.26; the mock has only a placeholder line).

**31, web search**
- Nothing new on the page of its own. Its key row comes with Secrets (35) and its settings with Settings > Tools (35).

## Windows swap installer

- Nothing on the Settings page. The installer's own messages and choices (finding the Runvil install, making sure no Gateway runs, keeping the old one, switching back) are proposed to you in plain language before it is built, as the roadmap says.

## Local model extras

**10, model names and the model list**
- Nothing new on the page.

**11, loading and unloading, the rest**
- Nothing new on the page of its own (the "load again" mark and the "would it fit" check are shown with a model's own settings, 36).

**12, load settings and model server options, the rest**
- Nothing new on the page of its own (the settings screen for one model is 36's).

**21, embeddings and rerank**
- Nothing new on the page of its own (the embedding model screen is 36's).

**13, graphics cards, memory and fitting**
- Nothing new on the page of its own (the finer "fits" marks are 36's).

**23, downloads, the rest**
- Nothing new on the page: the page always downloads into the models folder (S-20.18); choosing another folder is for programs only.

## Everything else

**32, dictation**
- Profiles: the small "speech" tag beside a speech model on a profile card, where a local model says "local" (S-20.22). (sketch approved, 2026-11-29, decision 626: sketches/profiles-speech.html)
- Profiles, the Edit and New panel: speech models in the tick list, each with its role in plain words (the fast one types while you speak, the accurate one corrects afterwards), and the rule shown as you click: at most one of each, the accurate one needs a fast one, a fast one alone is allowed; a plain hint saying which one to untick first, never a raw error (S-20.22, S-23.3; old bug runvil-gateway#29). (sketch approved, 2026-11-29, decision 626: sketches/profiles-speech.html)
- Profiles, the words under the tick list: "Changes to speech models take effect the next time the Gateway starts", in place of "Speech models come with dictation (feature 32)" (S-23.5). (sketch approved, 2026-11-29, decision 626: sketches/profiles-speech.html)
- No screen to add or change the speech models themselves or the speech settings: nothing asks for one (the settings file and routes only).

**14, more request routes; 15, request clean-up; 16, thinking and sampling; 17, tool-call repair; 18, streaming, waiting lines and stopping replies**
- Nothing new on the page (16's sampling defaults are edited with a model's own settings, 36).

**30, online providers, extras (with 34b)**
- When connecting: what each provider can do (pictures, tools, streamed replies), short notes, and suggested models (S-20.43, S-16.33).
- Prices beside each online model (S-20.43, S-16.34).
- The sheet's context sizes and abilities beside each model when connecting (S-20.43, S-16.35).
- Remote > Endpoints: change a connection in place, with its key asked for again when its address changes (S-20.43, S-16.36).
- Remote > Endpoints: add, change and remove a connection's extra headers (S-20.43, S-16.38).
- Remote > Endpoints: turn a connection off and on (S-20.43, S-16.39).
- Remote > Endpoints: remove one model from a connection (S-20.43, S-16.40).
- Remote > Endpoints: clear or replace a connection's key on its own (S-20.43, S-16.41).

**35, Settings, Secrets and Profiles screens**
- Profiles: "Starts next time" on the profile chosen for the next start, when it differs from the running one (S-20.22).
- Profiles: the panel that "＋ New profile" and "Edit" open, with the name and a tick list of local and speech models, and Save (staged) (S-20.22; the mock has the buttons but no panel).
- Profiles: the restart notice after Activate, "Restart the Gateway to start profile <name>.", and the switch's refusal messages (S-20.22).
- Profiles: the description line and the sample online-model profile are left out (your decision); the new note text replaces the mock's (S-20.22).
- Secrets: the box that opens on "＋ Add key" or "Replace", with Save (staged) (S-20.23; the mock has the buttons only).
- Secrets: what "＋ Add a key" offers (the rows without a key) (S-20.23; the mock has the button only).
- Secrets: the Hugging Face token row and the web search key row beside the connections (S-20.23).
- Secrets: the "Enter again" chip for a saved key that can't be read (S-20.23).
- Secrets: "From the environment variable <NAME>", "Set by the environment variable HF_TOKEN" and "A saved token is kept but not used while HF_TOKEN is set", with Remove (S-20.23).
- Secrets: the read-only list of the `.env` file's variables below the keys (S-20.23).
- Settings > Gateway: every setting with its value, default, when a change takes effect and where its value comes from; read-only settings marked "Change this by editing gateway.toml" or "Set by an environment variable"; keys shown only as status and hint (S-20.25; the mock has only a placeholder line).
- Settings > Gateway: the reports beside some settings: the Hugging Face cache's place, whether it exists and its free space; the home-network addresses; the public address's state, address and error (S-20.25).
- Settings > Gateway: the public address switch, usable only in a browser; in Workshop's panel the line "Turn this on from Settings opened from the tray." (S-20.25, S-3.21).
- Settings > Workshop: the line saying the Gateway keeps no Workshop settings (S-20.25).
- Settings > Dominions: the line saying dominions are not used yet, and any in the file, read only (S-20.25).
- Settings > Tools: the web search settings (S-20.25).
- Settings > About: the Gateway's version and license (S-20.27).
- Settings > Gateway: the "Stop the Gateway" button with its question and the stopped message, in a browser only (S-20.28). (sketched: sketches/stop-button.html; no approval found on record)

**36, Local and Discover extras**
- Local: the note under a model's row when its own limit is under 32,768 tokens (S-20.10; your decision of 2026-11-21: sketch first).
- Local: a model's own settings: load settings, sampling defaults, whether it would fit and what it would unload, one choice for both memory formats, extra options with their check, a chat template box with its check, adapters, Save (staged), and the "load again" mark; its layout is yours to decide (S-20.30).
- Local: copy a link carrying a model's load settings, and opening such a link (S-20.37).
- Local and Discover: the star that marks a favourite, with favourites listed first (S-20.35).
- The embedding model screen: which model answers embeddings and whether it runs, what another choice would download, choose a model and device (staged), "Use it anyway", Unload; the spec names no place for it (S-20.32).
- Discover: filters by uploader, size and format, recent searches, and ready-made lists such as trending (S-20.38).
- Low-disk warnings below 20 GB and below 5 GB free (S-20.39).
- The finer "fits on this computer" marks that replace the mock's fit badge in Local and Discover (S-20.40).
- Discover: the "Gated" and "Private" badges (S-20.42).
- The model-folders screen is listed under 22. (sketch approved)

**27, security extras**
- The public address switch and its report are in Settings > Gateway (listed under 35); 27 makes them work.
- Named keys for each program (S-3.16): the spec gives them routes but no screen. A question for you if you want one (it would go on the "later" list otherwise).

**28, logs and the request monitor**
- Settings > Logs (`#/settings/logs`): the list of log sources, the chosen log, "Follow", "Export", and in Workshop's panel only the line saying to open Settings in a browser from the tray (S-20.36).
- The request monitor (recent requests with prompt, reply and speed): the spec gives routes but no screen (S-21; your open question 10 on the missing logs and engines screens).

**24, ModelScope and faster downloads**
- Nothing new on the page of its own: the download source is a setting in Settings > Gateway (35). The download-method report (S-17.33) has no screen in the spec.

**19, pictures, audio and video**
- Nothing new on the page.

**20, adapters and helper models**
- Nothing new on the page of its own (adapters are picked in a model's own settings, 36).

**33, other engines**
- Your decision 623 (2026-11-29): until 33 is built, Settings > Engines shows a short note below llama.cpp listing the planned engines (SGLang, vLLM, AMD's NPU engine), "coming in a later version" (no sketch needed). When 33 is built, the list shows every engine, with the ones that can't run on this computer greyed out and a short reason.
- Settings > Engines (`#/settings/engines`): each engine with its state, version and why it can't run here; "Install engine" (asking first for a large download or a WSL install); progress with Cancel; "Roll back"; "Remove engine" and "Remove WSL environment", each asking first (S-22.25).
- Settings > Engines: the NPU catalog with Download, once the NPU engine is built (S-22.25).
- A local model's panel: the choice of engine among those installed that can serve it, staged (S-22.25).

**39, agent tools**
- The bar: how many changes and, when an agent key staged some, by whom ("3 changes staged by agent key <name>") (E-3.4).
- Review: who staged each line, and "Needs an API key" with an "Add key" button opening that connection's row on Secrets (E-3.4).
- A new address, `#/changes`, that opens Review; opened in a browser without signing in, it says to open it from the tray (E-3.4).

**40, Linux and macOS; 41, releases and last checks**
- Nothing new on the page.

**42, the spec's own "later" items**
- Nothing to build: the simple chat page at `/` (S-20.44) stays on the "later" list.
