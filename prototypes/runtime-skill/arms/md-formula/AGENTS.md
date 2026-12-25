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

## CVSS v3.1 base score formula

Weights: AV N 0.85, A 0.62, L 0.55, P 0.2. AC L 0.77, H 0.44. UI N 0.85, R 0.62. PR with S:U: N 0.85, L 0.62, H 0.27. PR with S:C: N 0.85, L 0.68, H 0.5. C, I, A: H 0.56, L 0.22, N 0.

1. ISS = 1 - (1-C)(1-I)(1-A)
2. Impact = 6.42 x ISS when S:U; 7.52 x (ISS-0.029) - 3.25 x (ISS-0.02)^15 when S:C
3. Exploitability = 8.22 x AV x AC x PR x UI
4. If Impact <= 0 the score is 0. Otherwise S:U: min(Impact + Exploitability, 10); S:C: min(1.08 x (Impact + Exploitability), 10)
5. Round UP to one decimal (4.02 becomes 4.1)
