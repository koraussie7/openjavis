# OpenJavis - Personal AI Voice Secretary

> The next opportunity built by people and AI together.
>
> AI makes the wealth, so that it can become people's next opportunity.

**English** · [한국어](README.ko.md)

OpenJavis is two things at once: a working **personal AI voice secretary** (the code in this repository), and a locally testable proposal for how the value it creates should be **shared back with people**. Quick start just below gets the app running; the vision sections further down set out the sharing proposal and how we intend to check it.

AI was born on people's knowledge and creativity, and on the effort of countless developers. We believe people should not be pushed aside from the gains of that progress.

We will not cover with easy consolation the concern that AI may replace some work and change the shape of jobs. Instead of promising that every job can be kept, we will build an operating structure so that the value created by change returns as funding and opportunity for new starts.

A future where people have more room to stand together, rather than a future that replaces people.

> **Status:** This is not yet a verified design. It does not guarantee that income appears just by using it, and it does not guarantee that it can prevent economic crisis, job loss, or AI dominance. It is not a statement validated by legal review or actual operation.

> **A note on collaboration:** this vision was drafted in collaboration with **Sesame** (the AI company behind the [Sesame CSM](https://github.com/SesameAILabs/csm) speech model our voice layer can run on). It reflects our own shared and honest intentions, not an endorsement, an official partnership, or a claim about Sesame's views or business. We name it so the source of the thinking is visible, the same way we name the open source we depend on.

---

## Quick start

Requirements: **Node.js >= 18.17** (see `package.json` → `engines`).

```bash
# 1) Install dependencies
npm install

# 2) (optional) copy env template — the app runs with no keys in simulated mode
cp .env.example .env

# 3) Run the server (serves the page plus WebSocket on /ws)
npm start            # http://localhost:8080

# During development (auto-restart on change)
npm run dev

# One-click: local LLM + server together (loads a local model, then the app)
npm run up
```

Useful switches:

- `JEV_MODE=sim` (default) — simulated session, no external API calls.
- `JEV_MODE=llm` — the agent's spoken lines come from an OpenAI-compatible endpoint.
- `JEV_MODE=full` — real judge / LLM / ASR / TTS adapters (see `server/adapters.js`).
- `SKIP_LOCAL=1 npm run up` — cloud only, no local LLM.
- Tests: `npm test` (unit + i18n + wav utils + session), `npm run test:smoke`.

---

## Project structure

```
openjavis/
├─ server/            Node server (Express + ws)
│  ├─ index.js        Entry: REST + /ws session, static serving at :8080
│  ├─ session.js      Call-session protocol / event stream (sim + real)
│  ├─ settings.js     Settings & health payloads (/api/settings, /api/health)
│  ├─ profiles.js     Persona list under the orb (/api/profiles)
│  ├─ adapters.js     Jev judge / LLM / ASR / TTS adapter wiring
│  ├─ adapters/       Individual provider adapters (toonstore, LLM, etc.)
│  ├─ cursor.js       Code-edit / chat / terminal API routes
│  ├─ audio.js        Audio helpers
│  ├─ lyra_tts.py     TTS helper (Python)
│  └─ qwen3_tts_server.py  Qwen3-TTS HTTP server (Python)
├─ public/            Front-end (no build step)
│  ├─ index.html      Main page (orb UI, persona cards)
│  ├─ client.js       Browser client: WS handling + UI logic
│  ├─ island.js       Presence / Island layer
│  ├─ settings.js     Settings form
│  ├─ personas.js     Persona definitions
│  ├─ i18n.js         UI localization strings
│  ├─ wav-utils.js    WAV encode/decode helpers
│  └─ style.css       Styles
├─ apps/web/          Web app shell (separate entry)
├─ src/
│  └─ ProfitSplitter.sol   Profit-distribution smart contract draft (BNB testnet)
├─ test/
│  ├─ ProfitSplitter.t.sol Solidity test for the splitter
│  └─ *.mjs                Smoke / ASR integration tests
├─ scripts/           Helper scripts (local LLM, TTS setup, probes, flashing)
├─ firmware/esp32/    ESP32 firmware (see firmware/esp32/README.md)
└─ docs/              Design notes (dual-LLM routing, TTS setup, go-live)
```

### Main endpoints

| Method | Path | Purpose |
|---|---|---|
| GET | `/` | Main page (`public/index.html`) |
| GET | `/api/profiles` | Persona list shown under the orb |
| GET | `/api/health` | Ready / provider snapshot |
| GET | `/api/settings` | Setup form descriptor |
| WS | `/ws` | Call session (see `server/session.js`) |

### Smart contract

The distribution promise is mirrored in `src/ProfitSplitter.sol`: confirmed stablecoin net profit is split across the fixed ratios, with recipients changeable only by the multi-signature owner. **It must be audited before any real funds are deposited**, and it does not (and cannot) prove the truthfulness of net profit — that is an accounting responsibility.

---

## An alternative for many opportunities, not a few AIs

We want to build a **different path** from the large operators led by OpenAI, Anthropic, and Elon Musk's AI businesses. The standard of competition is not only model size. Who decides direction, who shares the results, and who bears the cost of change should also be the standard of competition.

We will not let the fire of technology that humanity lit together illuminate only a few vaults.

This is neither a claim that a particular company has taken all the wealth, nor a declaration denying those companies' technical contributions. It is a promise to actually test sharing of results and responsible operation in the face of a structure where technology and economic decision-making are concentrated in a few.

We are no exception. If founders could freely change costs and distribution rules to favor themselves, it would be just another concentrated platform. We therefore propose that prior disclosure of rule changes, conflict-of-interest prevention, gathering of participants' opinions, and independent verification be included in the operating plan. Specific voting rights and legal rights will be settled separately when the founding structure is decided.

## A participatory AI economy that creates opportunities outside the company

Today's economic activity is closely tied to corporate employment and government institutions. To prepare for the possibility that AI changes their roles, people need not only a path back to existing jobs but also a path to start their own new income activities. We do **not** assert that governments or companies will disappear, and we do not offer this as a substitute for their employment or welfare systems. Rather than claiming to replace them, OpenJavis proposes an **additional** path of economic participation that can work alongside existing institutions.

The structure we propose is this cycle:

> A person's purpose → production and services using AI → revenue paid by customers → cost verification and confirmed net profit → reinvestment into development, re-start, and public good → new economic activity

We will not declare from the start that a national-scale alternative economy is complete. We will first verify whether a small paid service can cover its costs and make a net profit, whether promised distributions can actually be executed, and whether a supported person can create customers and revenue. We propose to keep the existing ratios, and a rule that does not reduce the support share through hidden deductions or ex-post changes.

What we want to build is not a society that entrusts livelihoods to AI, but an economy where people use AI to widen their own choice over their livelihood.

---

## Revenue Distribution and Return Promise

### 1. Purpose
This promise is to return the money created with AI to the re-start of people who lost jobs because of AI, and to the open-source developers who made this app possible.

### 2. Basic principles
- **The distribution basis is net profit, not revenue.** That is, the amount left after subtracting all costs — server costs, operating costs, taxes, payment fees, etc. — first.
- **We disclose how it will be used even before there is revenue.**
- **We disclose cost items and caps.** This is to prevent inflating costs to reduce net profit.
- **We aim for operation that can verify how much was actually earned and paid to whom.**
- **We do not promise revenue or guarantee a fixed support size.** If there is no distributable net profit, there is no distribution under these principles.

### 3. Distribution ratios (100% of net profit)
| Share | Ratio | Purpose |
|---|---|---|
| Re-start startup support | 40% | Micro-validation 15%, seed 15%, growth stage 10% |
| Developers | 30% | Result sharing for product development and maintenance |
| Open-source contributors | 10% | Support for maintainers of projects we actually depend on |
| Donation to neighbors in need | 10% | Support according to published criteria |
| Founders | 10% | Founder distribution according to the published ratio |
| **Total** | **100%** | |

- **Developers 30%** is result sharing for product development and maintenance.
- **Founders 10%** is received only by the published ratio.

---

## Re-start startup support: the goal is not to tell a story, but to create a chance to stand up again

Re-start startup support targets people who lost jobs due to AI adoption and who submit a startup plan. The goal is not the payment of funds itself, but helping to validate whether an idea can lead to real customers and revenue.

- **Micro-validation 15%**: supports small experiments to confirm customers' problems and demand.
- **Seed 15%**: supports prototyping and early customer acquisition based on validation results.
- **Growth stage 10%**: supports the next stage of teams where revenue has begun. This does not mean a formal investment round is guaranteed.

We propose the following operating rules.

- **Disclose before recruiting** the selection criteria, per-stage caps, and judges' interests and recusal criteria.
- Provide **result notice and a process for objection** even to those not selected.
- Verify job-loss circumstances with **the minimum necessary materials**, and do not make disclosure of sensitive stories a condition of support.
- State before recruiting whether the support is a **grant or an investment**.
- Do not raise investment or promise investment returns before legal review and operating rules are settled.
- Returns from investments go back into the fund to continue operating.
- Put a **cap** on what a single team can receive so it is not concentrated on one team. The cap amount is published in a separate document.

## Turning gratitude for open source into payment

- **Disclose and update quarterly** the open-source projects actually used and the distribution criteria.
- We propose a method of publicly reviewing criteria that consider **service dependency, contribution to core functions, and maintenance needs**, not just lines of code.
- This share follows the spirit of the **Open Source Pledge** — the principle of paying maintainers of the open source the app depends on directly. We will check official participation criteria and convert to official participation once joining is possible.
- We do not represent ourselves as an official participant or as certified.

## Before technology, we promise verifiable accounting

- **Disclose cost items, caps, and calculation basis first.**
- **Distinguish and define** whether developers' base labor costs are included in operating costs, and what the extra distribution of the 30% developer share of net profit is, so the same expense is not double-counted.
- The **monthly report** separates and shows revenue, costs, net profit calculation, amounts allocated per item, amounts actually paid, and unpaid balance.
- **External audit is a plan to adopt**, and we do not describe ourselves as audited before it is complete.
- **Smart contracts** are reviewed as an execution means to split confirmed and entered amounts by fixed ratios. They cannot determine missing revenue or false costs, nor guarantee the truthfulness of net profit.
- **Cost items are defined and capped before a period starts**, so the same expense line is never counted twice (e.g. developer base salary inside operating costs, and the developers' 30% share of net profit are kept as separate, defined items).
- The fund wallet is managed by **multisignature**.
- Receipts and monthly reports are published as files, and their hashes are recorded on-chain.
- **Personal information such as beneficiaries' names, stories, and conversation records is not recorded on-chain.**

---

## First proof: 10 paying users, a 4-week pilot

The following is a pilot proposal to review before execution. It does not mean recruitment or payment has started.

- Provide service to **10 paying users** for **4 weeks**, centered on one validated voice-assistant feature.
- **Disclose price, usage limits, and refund conditions before recruiting**, and record the actual service cost per customer.
- **Keep test payments and funds added by operators separate** from customer revenue.

The first judgment criteria for the pilot are three:

1. Actual renewal payments
2. Net profit that covers costs
3. Distribution execution that can be evidenced

A single success only shows potential; it does not prove a sustainable economic model.

## From one service to a public operating template anyone can apply

We want to develop this into a **public operating template** so that other communities and projects can review and modify this structure and apply it to their own economic activities. Instead of building one huge platform, we are experimenting with a way for multiple independent teams to share results.

- The **40%·30%·10%·10%·10% distribution of OpenJavis is an example of application for this project**. It is not a universal rule that forces the same ratios on other teams.
- Using the template does not eliminate applicable obligations such as corporate/business registration, tax, labor, and consumer protection.

## We disclose promise and execution separately

- Before the first disbursement, we settle the **legal and tax review in the operating country, payment method, accounting rules, and selection criteria and caps**.
- Public status is divided into **'Planned', 'In preparation', 'Operating', 'Verified'**, and the status changes **only when there is evidence and a date**.
- The foundation name is currently a **candidate**, not the name of an established organization.
- Foundation establishment and fundraising, and cryptocurrency receipt and payment, proceed after **confirming the law of the operating country**. Until then, we start with donation commitments.
- **Foundation name candidates**: Saegil Foundation, Rise Again Foundation.

### Current status

| Item | Status | Notes |
|---|---|---|
| Voice secretary app (this repo) | **Operating** (local / simulated by default) | Runs with `JEV_MODE=sim` with no keys; `full` mode needs provider keys. |
| Revenue distribution ratio (40/30/10/10/10) | **Planned** | Not yet applied to any real revenue. |
| `src/ProfitSplitter.sol` | **In preparation** (testnet only) | BNB testnet draft; not audited, no real funds. See [Smart contract](#smart-contract). |
| 10-user / 4-week pilot | **Planned** | Recruitment and payment have not started. |
| Public operating template | **Planned** | Example base only; not a universal rule. |
| Foundation / legal & tax review | **Planned** | Name is a candidate, not an established entity. |

A status changes **only when there is evidence and a date**. This table is where we keep that promise to ourselves first.

---

## The future we want to build

We do not aim for a future where people survive only by rejecting AI, nor a future where AI advances only by pushing people aside. We want to create a relationship where the value technology creates widens people's next choices, and people's new challenges give direction to technology.

> A future where people have more room to stand together, rather than a future that replaces people.

## License

This project is released under the **MIT License**. See [LICENSE](LICENSE) for the full text.

---

*This document sets out the openjavis project's commitment to transparency and social responsibility. The revenue distribution and operating structure are still proposals, and are not validated by legal review or actual operation.*
