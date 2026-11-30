# Sprint 21 builds (2026-11-29 night): Gemini

Each finished piece gets a fresh release build (try it with
SWAP-IN-NEW-GATEWAY.cmd; go back with SWITCH-BACK-GATEWAY.cmd) and two lines
on what's new. Newest last. The plan is PLAN-29a-3.md.
- **21.1, feature 29a (online providers, Gemini): the Gateway can translate chats into Google's own format and back.**
  Requests (with tools and pictures), whole replies and streamed replies, including Google's errors in the middle of a stream; nothing sends chats to Gemini yet (21.2), so there is nothing new to try.
- **21.2, feature 29a (online providers, Gemini): chats reach Gemini in Google's own format.**
  A Gemini connection in Google's own format now answers Workshop's chats, plain and streamed, with tools; your Google key goes only to Google, in Google's own key header, never in the address or the log. Adding it on the Remote page comes in 21.3.
- **21.3, feature 29a (online providers, Gemini): Google Gemini connects on the Remote page in Google's own format.**
  On the Remote page, Google Gemini now connects with just your key and the models you tick, in Google's own format (chats, streaming and tools); a Gemini connection you saved earlier the OpenAI way keeps working as it is.
