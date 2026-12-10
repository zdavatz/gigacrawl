# gigacrawl

Compare data centers worldwide.

This repository contains Rust generators that render a comparison of major AI /
cloud data-center operators' **power capacity (GW)** — operational vs. planned —
alongside **capital expenditure** figures pulled from SEC filings — FY2025 10-Ks
plus the latest filings (Q3-2026 10-Qs; Microsoft's and Oracle's FY2026 10-Ks).

## Outputs

- [`png/datacenter_capacity.png`](png/datacenter_capacity.png) — the chart as a
  styled table (title, header band, alternating rows, wrapped cells).
- [`pdf/datacenter_sources.pdf`](pdf/datacenter_sources.pdf) — **6 pages**, A4
  landscape: (1) the same table, where each row's **Capex** cell carries a
  clickable source link (public → annual **10-K on sec.gov** (**20-F** for
  Nebius) plus the latest **10-Q** (**6-K** for Nebius); **Anthropic** — public
  since its Nov 2026 IPO (Nasdaq: ANT) — links its **S-1** and **424B4**
  prospectus; private → primary announcement); (2) a **SEC financials** page (capex FY24, FY25 and latest
  FY26 / 9M-2026, 2026 guidance, PP&E, operating cash flow, capex÷OCF,
  leases-not-yet-commenced — incl. SpaceX, which reports xAI as its "SI" segment,
  and Anthropic: capex only $0.93B in 9M-2026 (14% of OCF) but **$451.2B of
  compute/infrastructure leases not yet commenced** — it rents rather than builds); (3) a
  **PP&E composition** page splitting audited PP&E into compute/servers vs. real
  estate vs. construction-in-progress vs. finance-lease ROU, each row linked to
  its filing;
  (4) an **AI labs** page with press/analyst estimates of the
  GPU/silicon vs. construction/power/land split for xAI and OpenAI (neither files
  its own SEC reports), plus Anthropic's now SEC-filed owned slice (424B4) —
  the exception for xAI being its compute, sold via SpaceX, whose IPO Free Writing
  Prospectuses disclose a Google compute deal at **$920M/mo for ~110k GPUs**,
  Oct 2026–Jun 2029 (FWP, 5 Jun 2026), and — via the BaFin-approved EU retail
  prospectus (FWP, 8 Jun 2026) — **Colossus I+II ≈1.0 GW of compute power**, a
  figure first filed in SpaceX's S-1 of 20 May 2026);
  (5) an **off-grid vs on-grid** page showing what each SEC filing actually
  discloses about how the data centers are powered — the finding being that
  **no filer** states grid vs. self-generation at the campus level (capacity
  itself is SEC-quantified only by CoreWeave, Nebius and now xAI-via-SpaceX), and
  the ~56 GW behind-the-meter (mostly gas) build-out is **invisible to SEC
  filings** (press/satellite-sourced, e.g. Cleanview);
  (6) a **world map of AI-compute distribution** — a choropleth of each
  country's share of the AI-chip compute that arrived Jan 2022 – Jun 2026
  ([Epoch AI](https://epoch.ai/data/ai-chip-imports) customs-based AI Chip
  Imports data, CC BY 4.0): US 70.2% (~7× China's 10.1%), EU-27 5.2%, Malaysia
  3.5%, India, Japan, Australia, UK … with a ranked top-24 list giving share,
  **H100-equivalents** and **physical chip count** (US: 19.35M H100-eq. from
  15.95M chips). The EU is one customs territory, so its member states share one
  colour. It is compared with **NVIDIA's 10-K/10-Q** revenue by customer-HQ
  location (US / Taiwan / China / Other — NVIDIA never breaks out Europe or any
  EU country), and a Taiwan footnote: Taiwan makes the chips (TSMC) and builds
  the servers (ODMs, ~20–24% of NVIDIA revenue, ~76% of which goes on to US /
  Europe end customers), so at most ~5% of NVIDIA revenue could stay there.
  Borders: Natural Earth 1:110m (public domain).
- `png/sec_financials.png` — page 2 rasterized for social posting (generated on
  demand by `--post-sec`).
- [`pdf/spacex_exposure.pdf`](pdf/spacex_exposure.pdf) — a separate one-page A4
  landscape table of **publicly-accessible funds that hold SpaceX**
  (Space Exploration Technologies) equity — who owns it going into its IPO, and
  what the stake is worth. SpaceX had been private (Form D only), so each
  holder's stake is disclosed in its own **Form N-PORT / N-CSR**; every row
  links to the verified filing on sec.gov. Columns: **SpaceX now (USD)** = the
  total fair value of all SpaceX lines in that filing (common share classes +
  preferred series + SPVs, summed); **Value at est. IPO** = that mark scaled by
  an illustrative $1.5–2T range (~1.2×–1.6× the ~$1.25T combined SpaceX+xAI
  valuation the marks reflect; the reported $1.77T IPO pricing is ~1.42×, inside
  the range) — a press-estimate sensitivity, **not** audited. Holders include
  Destiny Tech100 (DXYZ), the Baron and ARK funds, StepStone, Private Shares
  Fund, Coatue and BCAT; the two NYSE-listed funds (DXYZ, BCAT) show "— listed"
  for the IPO column since they are already market-priced. Footnotes cover the
  2 Feb 2026 SpaceX/xAI merger (the marks carry SpaceX common at the
  merger-implied ~$526.6/share, so part of each value is xAI), the diversified
  families holding small positions, and the Alphabet (GOOGL) historical-
  disclosure caveat. Built by the `spacex_exposure` binary; posted to LinkedIn
  as a native document by `datacenter_chart --post-spacex-doc`.

Covered: Amazon (AWS), Microsoft (Azure), Google (Cloud), Meta, Oracle (OCI),
CoreWeave (CRWV), xAI, Nebius (NBIS), OpenAI, Anthropic (ANT) — ordered by estimated
operational GW. CoreWeave and Nebius are **neoclouds** (they rent Nvidia GPU
capacity) and both file with the SEC — but CoreWeave is a domestic 10-K filer,
while Nebius is a foreign private issuer whose audited figures come from a Form
**20-F**; the source links in the tables are labelled accordingly.

## Build & run

Requires a Rust toolchain and the DejaVu Sans fonts (the binaries
`include_bytes!` them from `/usr/share/fonts/dejavu/`).

```sh
# Generate the PNG chart -> png/datacenter_capacity.png
cargo run --release --bin datacenter_chart

# Generate the linked PDF table -> pdf/datacenter_sources.pdf
cargo run --release --bin datacenter_pdf

# Generate the SpaceX private-exposure PDF -> pdf/spacex_exposure.pdf
cargo run --release --bin spacex_exposure
```

## Post the chart to LinkedIn

`datacenter_chart` can publish the rendered PNG to LinkedIn. It uses **its own**
LinkedIn app credentials (kept separate from other projects so tokens don't
collide), read from `linkedin_credentials.json` / `linkedin_token.json` in the
current directory or `$HOME` (both gitignored).

One-time setup:

1. Create a LinkedIn app at <https://www.linkedin.com/developers/>. Add the
   products **"Sign In with LinkedIn using OpenID Connect"** and
   **"Share on LinkedIn"**, and add the redirect URL
   `http://localhost:8092/callback`.
2. Save the app keys to `linkedin_credentials.json`:
   ```json
   {"client_id": "...", "client_secret": "..."}
   ```
3. Authorize (opens a browser, writes `linkedin_token.json`):
   ```sh
   cargo run --release --bin datacenter_chart -- --auth
   ```

Then render **and** post in one step:

```sh
cargo run --release --bin datacenter_chart -- --post-linkedin
```

## Post the chart to X (Twitter)

`datacenter_chart --post-twitter` (alias `--post-x`) uploads the PNG via the
v2 `/2/media/upload` endpoint and tweets it via v2 `/2/tweets`, signed with
**OAuth 1.0a** (image upload requires OAuth 1.0a — OAuth 2.0 tokens are not
accepted). Credentials come from `twitter_credentials.json` (cwd or `$HOME`):

```json
{"consumer_key":"...","consumer_secret":"...","token":"...","secret":"..."}
```

If that file is absent it falls back to the first profile in `~/.twurlrc`. All
four values must come from the **same** app, and the app's **User
authentication settings** must be **Read and write** (regenerate the Access
Token *after* enabling write).

```sh
cargo run --release --bin datacenter_chart -- --post-twitter
# flags compose: --post-linkedin --post-twitter posts to both
```

### Post the SEC financials page

`--post-sec` rasterizes **page 2** of `pdf/datacenter_sources.pdf` (the SEC
10-K financials table) to `png/sec_financials.png` (via `pdftoppm`) and posts it
to **both** LinkedIn and X with an SEC-specific caption:

```sh
cargo run --release --bin datacenter_chart -- --post-sec   # needs pdftoppm + the PDF
```

### Post PDF pages 1–5 as images

`--post-pdf` rasterizes **PDF pages 1–5** (page 6, the world map, is not yet
included) (`pdftoppm -r 200` →
`png/pdf_page-{1,2,3,4,5}.png`) and publishes them as a **single multi-image post**
to **LinkedIn** (`multiImage`, all 5) and, best-effort, to **X** (first 4 — X caps
multi-image posts at 4 images). The
caption always links to the full clickable PDF on GitHub. Network-restricted
variants:

```sh
cargo run --release --bin datacenter_chart -- --post-pdf        # LinkedIn + X
cargo run --release --bin datacenter_chart -- --post-pdf-li     # LinkedIn only
cargo run --release --bin datacenter_chart -- --post-pdf-x      # X only (multi-image)
cargo run --release --bin datacenter_chart -- --post-pdf-thread # X reply-chain thread (pages 1–5)
```

### Post the PDF itself to LinkedIn (native document)

`--post-pdf-doc` uploads `pdf/datacenter_sources.pdf` to LinkedIn as a **native
document post** (Documents API → `content.media`), which renders in-feed as a
swipeable, downloadable carousel rather than flat images. The caption (in
`main.rs`) summarizes all six pages and leads with the Dec 2026 additions —
Anthropic's IPO-prospectus figures and the page-6 world map of AI compute:

```sh
cargo run --release --bin datacenter_chart -- --post-pdf-doc    # LinkedIn only
```

Note: LinkedIn's in-feed PDF viewer **rasterizes** the pages, so the per-figure
10-K hyperlinks are clickable only after a reader **downloads** the PDF — the
caption points at the GitHub copy for click-through. X accepts no PDFs.

### Send the PDF to a Signal group

`src/signal.rs` integrates [presage](https://github.com/whisperfish/presage)
(the Rust client stack on the official libsignal crates; git-only — Signal
publishes nothing to crates.io). This machine acts as a **linked secondary
device** of your Signal account, like Signal Desktop; the protocol state lives
in `signal_store.db3` (cwd or `$HOME`, gitignored — treat it like a token file,
it can send messages as you).

```sh
cargo run --release --bin datacenter_chart -- --signal-link       # once: QR scan with the phone
cargo run --release --bin datacenter_chart -- --signal-groups     # list groups: <master key>  <title>
cargo run --release --bin datacenter_chart -- --post-signal <group> [message]  # send the PDF
cargo run --release --bin datacenter_chart -- --signal-messages <group>        # dump thread (debug)
cargo run --release --bin datacenter_chart -- --signal-delete <group> <ts>     # delete-for-everyone
```

`--signal-link` renders the provisioning QR to `/tmp/signal_link_qr.png` and
opens it in the default image viewer (terminal QR art is unreliable); scan it
quickly — the provisioning socket times out after a minute or two; on
"no provisioning message received" just rerun. `<group>` is the 64-char hex
master key or a unique title substring. Groups appear in `--signal-groups`
only after a message in them has been synced. Building needs **protoc ≥ 3.12**:
if the system one is older, drop a
[protoc release binary](https://github.com/protocolbuffers/protobuf/releases)
into `~/.local/protoc` and build with `PROTOC=~/.local/protoc/bin/protoc`.

### Publish the PDF on ywesee.com

The PDF is also published on the ywesee.com homepage (a PmWiki site; repo
[zdavatz/ywesee.com](https://github.com/zdavatz/ywesee.com)). Copy it into the
wiki's uploads, then add a news item to `Main.Home` as described in that repo's
CLAUDE.md (ISO-8859-1, newest item on top):

```sh
scp pdf/datacenter_sources.pdf \
  zdavatz@135.181.85.176:/var/www/ywesee.com/doc/uploads/Main/gigacrawl_KI-Rechenzentren_SEC_<D.M.YYYY>.pdf
```

The 10.12.2026 item links
<https://ywesee.com/uploads/Main/gigacrawl_KI-Rechenzentren_SEC_10.12.2026.pdf>.

### Post a single PNG to X

`--post-png <path> <caption>` posts one PNG as a plain standalone tweet —
general-purpose, and the most reliable tweet form on X pay-per-use (see below).

```sh
cargo run --release --bin datacenter_chart -- --post-png png/pdf_page-2.png "caption text"
```

Notes on X posting:
- X discontinued the free API tier in Feb 2026 — posting is pay-per-use (needs
  API credit) or a legacy paid plan.
- A `401`/`code 89` means the OAuth credentials are invalid or the four values
  are from different apps; a `403` means the account/plan lacks write or credit.
- **Pay-per-use `POST /2/tweets` 403:** as of mid-2026 X pay-per-use accounts
  hit `403 "You are not permitted to perform this action"` on the *tweet create*
  call in two situations, while `POST /2/media/upload` always succeeds:
  (a) **multi-image** posts and **reply** tweets (threads) appear to be blocked
  outright on this tier; (b) even plain single-image posts succeed only a few
  times before further creates 403 — consistent with a short-window **write
  rate-limit** returned as `403` rather than `429`. `--post-pdf` therefore treats
  X as best-effort and still succeeds if LinkedIn posts; for X, plain
  single-image `--post-png`/`--post-twitter` (spaced out) is the reliable path.
  **Update (10 Dec 2026):** reply threads work again — all six PDF pages were
  posted as a 6-tweet thread (one image per tweet, ~20 s apart) with no `403`.
  Multi-image posts were not re-tested; X caps them at 4 images anyway.
- X accepts only **images/video** — not PDFs. The PDF lives in the repo and is
  referenced by link in the post text.

## Data sources & caveats

- **Capex / PP&E** come from SEC EDGAR (`data.sec.gov` XBRL + filing text):
  FY2025 10-Ks and the latest filings as of Dec 2026 — Q3-2026 10-Qs, Nebius's
  Q3 6-K, SpaceX's Q3 10-Q / IPO prospectus, and Microsoft's (FY ends June) and
  Oracle's (FY ends May) FY2026 10-Ks, and Anthropic's IPO prospectus (S-1 /
  424B4, Nov 2026). Alphabet and Meta report PP&E including finance-lease right-of-use
  assets.
- **Gigawatt capacity figures and site locations** are press/analyst-sourced —
  SEC filings mostly do **not** disclose data-center capacity in gigawatts. The
  exceptions: SpaceX's 10-Q KPI "nameplate compute" (xAI, 1.7 GW at 30 Sep
  2026), CoreWeave's and Nebius's annual reports, and power figures in
  CoreWeave's / Oracle's 8-K earnings releases.
- **Country compute shares** (page 6) are Epoch AI estimates from customs data
  (arrivals, in H100-equivalents and chip units, 2022 Q1 – 2026 Q2) — not SEC
  figures and not installed capacity; ranges are wide. Taiwan is not captured
  (chips made and used there never cross a border).
- SEC figures are as of Dec 2026; press GW estimates date from mid-2026.
- **Verified against EDGAR (10 Dec 2026):** 109 SEC figures were re-checked
  against the filings. Corrected: "leases not yet commenced" now compares
  matching dates (Dec-25 → Sep-26; the total roughly *doubled*, not tripled —
  Microsoft's and Oracle's baselines had been mid-2025 values); the Anthropic
  $1.25B/mo SpaceX lease covers Colossus I+II (~325k GPUs) and, like xAI's
  ≈1.0 GW, was first disclosed in SpaceX's S-1 of 20 May 2026 (not the June
  FWPs); Alphabet's equity raise is $84.75B (upsized from $80B; $61.9B received
  by 30 Sep 2026); Meta's new Class C is a non-voting stock dividend (no stated
  funding purpose); Oracle's construction-in-progress quote; Nebius PP&E +248%.
  Anthropic's own 424B4 (Nov 2026) supersedes the S-1 lease figure: the
  SpaceXAI arrangements were amended May–Oct 2026 to up to $120.5B into 2029
  (~$3.1B/mo once fully delivered, expected Dec 2026). Its $451.2B of leases
  not yet commenced (Dec-25: $50.2B) is the right figure; the $156.2B in its
  VIE note is only the VIE-related exposure.

## License

GPL-3.0 (see [`LICENSE`](LICENSE)).
