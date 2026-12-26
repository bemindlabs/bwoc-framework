---
title: ระบบดีไซน์
parent: ภาษาไทย
nav_order: 14
---

# Design System — token สำหรับ user interface ของ BWOC

source of truth เดียวคือ **`bwoc-core::design`** (`crates/bwoc-core/src/design.rs`) ใช้ palette เดียวกับ `bwoc.bemind.tech` (`bwoc-site/src/styles/base.css`) CLI, terminal UI ทั้งสองตัว และเว็บจึงดูเป็นผลิตภัณฑ์เดียวกัน ผู้ใช้ token ได้แก่ output ของ `bwoc` (banner และข้อความแจ้ง), `bwoc chat --tui` กับ `bwoc fleet` (`bwoc-tui`), `bwoc loop` (`bwoc-loop-tui`) และ desktop chat (`bwoc-chat`, egui ใช้ครึ่ง `rgb`) ก่อนมี token แต่ละตัว hardcode palette ของตัวเองจน drift — สีเหลืองมีสามความหมายบนจอเดียว, ตัวอักษร "muted" บางจุดแทบมองไม่เห็น และ activity สองสถานะใช้ glyph ตัวเดียวกัน

token เป็น **plain data** (ไม่มี type ของ ratatui/egui) เพื่อให้ `bwoc-core` ยัง dependency-lean และ frontend ใดก็ใช้ได้

## หลักการ

1. **Redundant coding** — สถานะต้องไม่พึ่งสีอย่างเดียว: ทุก status จับคู่ *glyph ที่ต่างกัน* กับ label ชุด glyph ของ activity ต่างกันเป็นคู่ ๆ ทุกตัว มี unit test คุม
2. **Signal economy** (มัตตัญญุตา) — ศูนย์แสดงเป็น `—`; attention indicator ปรากฏเฉพาะเมื่อมีค่า แสดงเฉพาะสิ่งที่สำคัญ
3. **หนึ่งสีหนึ่งความหมายต่อจอ** — selection ห้ามใช้ hue เดียวกับ idle/title (มี test คุม)
4. **เคารพ theme แต่แบรนด์มาก่อน** — terminal ที่ประกาศว่ารองรับสี 24-bit (`COLORTERM=truecolor`/`24bit` หรือ `TERM=*direct*`) ได้ค่า `rgb` ตรงตาม token ส่วน terminal อื่นได้ครึ่ง `ansi` theme ของผู้ใช้จึงยังกำหนดเฉดเอง pixel UI (egui) ใช้ `rgb` เสมอ และ output แบบบรรทัดของ CLI ใช้ `ColorToken::fg_escape` ซึ่งเลือกแบบเดียวกัน

## Colour token (`design::color`)

แต่ละ token คือ `ColorToken { ansi, rgb }` — เลือกตาม **บทบาท** ไม่ใช่ตามสี

| Token | บทบาท | ที่มาบนเว็บ | ANSI | RGB |
|---|---|---|---|---|
| `ACCENT` | accent ของแบรนด์/การโต้ตอบ — border ของ pane ที่ active, key label, ตัวนับ | `--saffron` | Yellow | `F5A524` |
| `TITLE` | ชื่อผลิตภัณฑ์ / wordmark บน banner | `--saffron` | Yellow | `F5A524` |
| `TEXT` | ข้อความหลักที่ไม่ใช่สถานะ | `--fg` | White | `F4F1EA` |
| `ON_ACCENT` | ตัวอักษรที่วางบน `ACCENT` (แถบสถานะ, คำสั่งที่เลือก) | `--on-accent` | Black | `1A1203` |
| `SELECTION_BG` / `SELECTION_FG` | แถวที่เลือก (ตั้งใจ **ไม่ใช้** saffron) | `--border` / `--fg` | Blue / White | `2A2F42` / `F4F1EA` |
| `WORKING` | session กำลังทำงานจริง | `--run` | Green | `34D399` |
| `IDLE` | session ยังอยู่แต่ไม่มี output ล่าสุด | trust shell | Yellow | `FFD48A` |
| `RUNNING` | process ทำงานอยู่ (ต่างจาก WORKING) | จุดโมเดล | Cyan | `9EADDB` |
| `STALE` | มี marker แต่ process หายไป | `--fg-faint` | Gray | `7C8296` |
| `MUTED` | ลดความเด่นแต่ยังอ่านได้ (ต่ำสุดที่ Gray ไม่ใช้ DarkGray) | `--fg-dim` | Gray | `A6ADC0` |
| `SUCCESS` / `WARNING` / `DANGER` | ผลลัพธ์ | `--run` / trust shell / `--danger` | Green / Yellow / Red | `34D399` / `FFD48A` / `FF4038` |
| `SECONDARY` | ส่งแล้วและกำลังรอ เสียงที่สองที่ไม่ใช่ทั้งผ่านและไม่ผ่าน | `--lotus` | Magenta | `E879A8` |
| `USER` / `SYSTEM` | บทบาทใน chat transcript | จุดโมเดล / `--fg-dim` | Blue / Gray | `9EADDB` / `A6ADC0` |

มี test คุมให้ทุก token เป็นค่าที่เว็บใช้จริง

## Glyph token (`design::glyph`)

| Token | Glyph | ความหมาย |
|---|---|---|
| `ACTIVITY_WORKING` | `◉` | กำลังทำงานจริง |
| `ACTIVITY_IDLE` | `◑` | ยังอยู่ ไม่มี output ล่าสุด |
| `ACTIVITY_RUNNING` | `●` | process ทำงานอยู่ |
| `ACTIVITY_STALE` | `○` | มี marker แต่ process หาย |
| `ACTIVITY_NONE` | `—` | ไม่มี session |
| `RUNTIME_ALIVE` / `RUNTIME_DEAD` | `●` / `○` | สถานะ daemon |

## ระยะห่างและ typography (`design::space`)

| Token | ค่า | ความหมาย |
|---|---|---|
| `MESSAGE_GAP` | `8.0` | ช่องว่างแนวตั้งระหว่างข้อความใน transcript (egui points) |
| `LINE_HEIGHT_FACTOR` | `1.4` | line height ÷ font size — เผื่อที่ให้สระ/วรรณยุกต์ไทยที่ซ้อนบนล่าง |

## วิธีใช้ token

**ratatui** — แต่ละ TUI มี `tone()` mapper ราว 20 บรรทัด: RGB ตรงตัวบน terminal 24-bit และสีแบบมีชื่อบน terminal อื่น

```rust
use bwoc_core::design;
fn tone(t: design::ColorToken) -> Color {
    if design::truecolor() { let (r, g, b) = t.rgb; return Color::Rgb(r, g, b); }
    match t.ansi { Ansi::Yellow => Color::Yellow, /* … */ }
}
// เช่น
Style::default().fg(tone(design::color::ACCENT))
```

**Output แบบบรรทัดของ CLI** — `ColorToken::fg_escape(bold)` คืน SGR sequence และเลือก RGB หรือสีแบบมีชื่อด้วยเงื่อนไขเดียวกัน

```rust
print!("{}BWOC{}", design::color::TITLE.fg_escape(true), "\x1b[0m");
```

**egui** — ใช้ครึ่ง `rgb` ตรง ๆ:

```rust
let (r, g, b) = design::color::USER.rgb;
egui::Color32::from_rgb(r, g, b)
```

เปลี่ยน palette = แก้ไฟล์เดียวที่ `design.rs`; invariant test (glyph ต่างกันเป็นคู่, selection ≠ hue ของ idle/title, muted ≠ DarkGray) คุมหลักการไว้

## ดูเพิ่ม

- `crates/bwoc-core/src/design.rs` — token + invariant test
- [`HARNESS.th.md`](HARNESS.th.md) — runtime เบื้องหลัง chat UI
