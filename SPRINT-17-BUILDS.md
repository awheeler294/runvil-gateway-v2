# Sprint 17 builds (day of 2026-11-27): visible screens

Each finished piece gets a fresh release build (try it with
SWAP-IN-NEW-GATEWAY.cmd; go back with SWITCH-BACK-GATEWAY.cmd) and two lines
on what's new. Newest last.
- **17.1, Try it (API page, item 7b): send reading requests from the API page.**
  Open a route on the API page (or /docs) and press Try it: reading routes send for real and show the answer, status, type, size and time;
  changing routes show a greyed button for now, and routes that stop the Gateway, take a key, never end or return a file explain why there is none.
- **17.2, Try it (item 7b): changing requests, with "Are you sure?".**
  Routes that change something now have an orange Try it with a body box (keys shown only as "***"), a dry-run tick and "Are you sure?" before anything is sent;
  Apply, unload, clearing caches and removing model files ask in red, and a key typed into a body is refused before it can leave the page.
- **17.3, Try it (item 7b): chats, web search and other requests that change no settings.**
  These now have an orange Try it with a lighter "Are you sure?" (an online model or Brave may charge); chats are sent whole and wait up to 5 minutes.
  Try it is now complete on the API page and /docs.
