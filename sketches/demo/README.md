# The Gateway page demo (milestone 17.9)

`sketches/gateway-demo.html` is one file you can open by double-clicking.
It runs the real Settings page (the code in `web/src`) with made-up sample
data, so the page can be shown without a Gateway running. A banner at the
top says "Demo with made-up data — no Gateway is running".

- Every screen that is built works: Local, Remote, Profiles, Logs (with
  its Requests tab), API (Try it answers from the sample data) and
  Settings (System, Engines, API Keys, Security), plus Model folders and Add a model.
- The Settings section not built yet (General) shows
  "Not built yet — coming in a later sprint".
- Clicks work in memory only: loading and unloading a model, staging and
  applying changes, activating a profile, Try it. Reloading the file
  starts over.
- Nothing leaves the page: no network calls, all pictures are inside the
  file. Nothing is real: folders are under `C:\Users\demo`, keys show
  masked.
- If the page ever asks for something the demo has no answer for, a red
  strip in the bottom-left corner names it.

The Gateway itself and its page (`web/dist`) contain none of this.

## Files

- `fake.ts`: stands in for the Gateway, answering the page's calls.
- `state.ts`: the answers that change when you click.
- `data.ts`: the made-up sample data.
- `images.ts`: puts the page's pictures inside the file.
- `placeholders.ts`: the "Not built yet" Settings sections.
- `demo.css`: the banner and the placeholders' look.
- `build.ts`: builds the one file.

## Rebuild it

From the repository's top folder, after any change to the page:

    node sketches/demo/build.ts

Then check it (both run without a browser):

    web/node_modules/.bin/tsc -p sketches/demo/tsconfig.json
    cd web && npm run test:unit

`npm run test:unit` includes `web/tests/demo-privacy.test.ts`, which fails
if the demo holds this computer's user name, the owner's name or anything
shaped like a real key. The browser test `web/tests/demo.spec.ts` opens the
demo and visits every screen (run with the other browser tests).
