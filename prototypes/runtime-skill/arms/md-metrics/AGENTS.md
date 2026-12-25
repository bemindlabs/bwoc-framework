# Skill available to you

---
title: Severity Scoring
aliases: []
tags:
  - type/skill
  - domain/audit-reporting
maturity: L2
---

# 🎯 Severity Scoring

> [!abstract] ให้คะแนนความรุนแรงของ vulnerability และ incident แบบ CVSS-like พร้อมจัดลำดับความเร่งด่วน — เพื่อให้ทีมรู้ว่าต้องแก้อะไรก่อน.

## Domain

Security findings ที่รับจาก upstream agents (vulnerability reports, incident alerts, audit gaps); ใช้ CVSS v3.1 base score เป็นกรอบหลัก ปรับด้วย business context ของ workspace

## Inputs

- Finding description พร้อม technical detail (vulnerability type, affected component, attack vector)
- Business context: ความสำคัญของระบบที่ถูกกระทบ (critical/high/medium/low asset tier)
- Exploitability information: มี PoC หรือ in-the-wild exploit หรือไม่
- Environment context: internet-facing หรือ internal-only

## Outputs

- **Severity Score** — ตัวเลข 0.0–10.0 (CVSS-like) พร้อม label: Critical (9–10) / High (7–8.9) / Medium (4–6.9) / Low (0.1–3.9) / Informational (0)
- **Score Breakdown** — อธิบาย vector แต่ละองค์ประกอบ: Attack Vector, Attack Complexity, Privileges Required, User Interaction, Scope, Confidentiality/Integrity/Availability impact
- **Priority Ranking** — ถ้ามีหลาย finding จัดลำดับ 1, 2, 3… พร้อม rationale ว่าทำไมถึงเร่งด่วนกว่า
- **Recommended SLA** — Critical: 24h / High: 7d / Medium: 30d / Low: 90d (ปรับได้ตาม policy)

## Verification Gates

- ทุก score มี breakdown อธิบายครบทุก vector — ไม่มี score ที่ไม่มีที่มา
- ตรวจ consistency: finding ที่คล้ายกันได้คะแนนในช่วงเดียวกัน (±1.0) เว้นแต่มีเหตุผล
- Business context modifier ถูกระบุชัดเจนถ้าปรับ base score ขึ้นหรือลง
- ผ่าน impartiality check ตาม [[../mindsets/impartial-verdict|impartial-verdict]] — ไม่ให้คะแนนต่ำเพื่อลด alarm

## Out of Scope

- การยืนยันว่า vulnerability มีอยู่จริง (verification/reproduction) — นั่นคืองานของ zhongkui
- Risk acceptance หรือ exception approval — นั่นคือการตัดสินใจของ human stakeholder
- Threat modeling หรือ attack tree — ดู [[compliance-audit]] สำหรับ control gap ที่เปิดให้ threat เหล่านั้น

## CVSS v3.1 metrics — what each value means

Read each metric off the finding:

- **AV (attack vector)** — `N` over a network or the internet; `A` only from the same local network segment; `L` needs a local account or shell on the machine; `P` physical access.
- **AC (attack complexity)** — `L` no special conditions; `H` needs a hard-to-hit window, race or other special preparation.
- **PR (privileges required)** — `N` no credential; `L` an ordinary user account; `H` admin or root.
- **UI (user interaction)** — `N` no other person has to act; `R` a victim must click or otherwise act.
- **S (scope)** — `U` the impact stays in the vulnerable component's own security authority; `C` the impacted component belongs to a different authority (e.g. flaw in the web server, damage in the victim's browser or in the underlying OS).
- **C, I, A (confidentiality, integrity, availability)** — `N` none; `L` some; `H` total loss.
