# Provider logos (decision 477, recorded 2026-11-26)

Each file is a clean rebuild of the downloaded original: only `<svg viewBox>`,
`<title>` and `<path fill d>`; the path data is copied unchanged. `web/build.ts`
copies them unchanged into `dist/icons/providers/`. The page's logo tiles
are 46 px in the list and 56 px in the details; the logo itself is shown at
24 px and 32 px, never larger than Runvil's 32 px mark
(`web/src/screens/providers/logos.ts`). Decision 478: OpenAI's black logo
and Baidu's blue sit on a light tile (`#ffffff`); the white logos
(OpenRouter, Mistral, ElevenLabs, Deepgram, Soniox) on the design's dark
tile (`#0c0e14`); Soniox's icon is shown with rounded corners.
A logo here is a company's trademark: the icon collection's licence covers
the drawing only, so each company's own rules below still apply. Every
company also forbids implying endorsement or partnership; show the logo
only to name the provider, never larger than Runvil's own mark.

| File | Source | Licence / terms | Guidelines | Rules for the page |
|---|---|---|---|---|
| openai.svg | https://openai.com/brand/ (Blossom_Light.svg, images.ctfassets.net/kftzwdyauwt9/3hUGLn3ypllZ0oa01qOYVq/…/Blossom_Light.svg) | OpenAI Marks usage terms on the brand page: use only when it directly relates to OpenAI services; permission non-exclusive, revocable | https://openai.com/brand/ | Official colour is black (kept). Don't add colours, stretch, crop or alter; not over busy images; keep the prescribed clear space (the viewBox is the brand page's clear-space box, so scale the whole file); don't feature it more prominently than our own name. Shown black on a light tile (decision 478): the brand page offers no white Blossom. |
| openrouter.svg | https://openrouter.ai/brand (glyph-cloud.svg, the "Cloud" glyph for dark backgrounds) | OpenRouter brand page (assets offered for download) | https://openrouter.ai/brand | Colour `#FCFCFE` on dark (the "Volt" `#C8FF00` glyph is the other dark-background choice). Don't stretch, recolour or remix. |
| mistral.svg | Simple Icons 16.38.1, `mistralai` (https://github.com/simple-icons/simple-icons) | CC0-1.0 (drawing); Mistral: "Partners and collaborators are welcome to use our brand" | https://mistral.ai/brand | Shown white: the official monochrome icon (Icon-Mistral-White.png). Mistral prefers the gradient icon, which is PNG only on its page (could not be fetched; it would need its own rebuild). Don't recolour (white or the official gradient only), stretch, rotate, frame, or put on a coloured background; respect clear space. |
| elevenlabs.svg | https://elevenlabs.io/brand (elevenlabs-symbol.svg) | ElevenLabs brand guidelines for third-party materials | https://elevenlabs.io/brand | Black or white only (white here, for the dark tile). Clear space: the holding shape is 3× the symbol's height (the 876 viewBox includes it; scale the whole file). Never redraw the symbol as "II" or "11". |
| deepgram.svg | https://design.dx.deepgram.com/brand/foundations/logos (lettermark-dark.svg) | Deepgram brand resources (newsroom media kit) | https://deepgram.com/company/newsroom | Black or white only (white, the dark-background file). Not the green from other sources. No size or clear-space numbers published. |
| soniox.svg | https://soniox.com/brand (soniox-icon-black-white.svg) | Soniox brand page | https://soniox.com/brand | Icon = black square with white wordmark. Always with a corner radius matching the surface (the tile's rounded corners do this). Monochrome preferred (white on dark); generous space. |
| baidu.svg | Simple Icons 16.38.1, `baidu` (source baidu.com) | CC0-1.0 (drawing); no Baidu guidelines found | none published | Colour `#2932E1` (Simple Icons' listed brand colour). No rules found; don't alter. Shown on a light tile (decision 478), since it has low contrast on the dark one; changing the colour needs the owner's OK. |

## Providers that keep the two-letter mark

| Provider | Why |
|---|---|
| anthropic | Trademark guidelines: use only as permitted and in materials Anthropic approves beforehand (https://www.anthropic.com/legal/trademark-guidelines). |
| gemini | Google: refer to Google APIs in plain text; logos need a partnership and brand-team approval (https://partnermarketinghub.withgoogle.com/brands/google/use-cases/product-co-branding/). |
| groq | Trademark policy: no Groq logos in UI without a licence (https://groq.com/trademark-policy). |
| deepseek | Open Platform terms 5.2–5.3: no DeepSeek logo without permission (https://cdn.deepseek.com/policies/en-UK/deepseek-open-platform-terms-of-service.html). |
| xai | Brand guidelines page refused automated reading (https://x.ai/legal/brand-guidelines); no allowed-licence copy. Not settled. |
| moonshot | Logo terms: licensed only for editorial, media and non-commercial use (https://www.kimi.ai/policies/logo-usage-terms). |
| nvidia | Logo needs NVIDIA's written authorisation (https://www.nvidia.com/en-us/about-nvidia/legal-info/logo-brand-usage/). |
| minimax | Brand book grants no licence; Simple Icons copy is under a custom licence, not CC0 (https://www.minimax.io/brand-vi). |
| stepfun | No official brand page found; only unofficial copies (possibly the pre-2026 logo). Not settled. |
| meta | All use of the Meta logo needs Meta's approval (https://www.meta.com/brand/resources/meta/company-brand/). |
| cohere | Logos for editorial use only; other uses need permission (cohere.com/news). |
| azure_speech, foundry | Microsoft: logos and product icons never without an express licence (https://www.microsoft.com/en-us/legal/intellectualproperty/trademarks). |
| bedrock | AWS: only the "Powered by AWS" logo under its terms; product icons not licensed (https://aws.amazon.com/trademark-guidelines). |
| leonardo | No official brand page or allowed-licence copy found. Not settled. |

Qwen keeps the two-letter mark (the conductor, 2026-11-26, decision 478):
Alibaba Cloud's terms ask for written consent to use its trademarks, and
the Qwen model licence grants no trademark rights.
