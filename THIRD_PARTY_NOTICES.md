# Third-party notices

## Bundled with the application

### Lucide icons
Outline icon paths in `src/components/Icon.svelte` are taken from [Lucide](https://lucide.dev).

```
ISC License

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT).
All other copyright (c) for Lucide are held by Lucide Contributors 2022.

Permission to use, copy, modify, and/or distribute this software for any purpose with or
without fee is hereby granted, provided that the above copyright notice and this permission
notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
```

Rust and JavaScript dependencies are listed in `Cargo.lock` and `package-lock.json`; each is distributed under its own licence.

## Downloaded at run time (not included in this repository or the installers)

| Model | Source | Licence |
|---|---|---|
| CLIP ViT-B/32 (OpenAI) | `immich-app/ViT-B-32__openai` | MIT |
| SigLIP2 ViT-B/16, ViT-L/16-384 (Google) | `immich-app/ViT-B-16-SigLIP2__webli`, `immich-app/ViT-L-16-SigLIP2-384__webli` | Apache-2.0 |
| InsightFace buffalo_s, buffalo_l, antelopev2 | `immich-app/buffalo_s`, `immich-app/buffalo_l`, `immich-app/antelopev2` | Non-commercial research use only |

The InsightFace models may not be used commercially. See the [InsightFace licence](https://github.com/deepinsight/insightface#license) for details.
