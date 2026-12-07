//! Generates a landscape PDF table (mirroring the PNG chart) of data-center
//! power capacity. Each row carries one source hyperlink in the Capex column:
//! public companies link to their FY2025 10-K on sec.gov, private companies to
//! their primary public announcement. Alphabet adds a second link (the FWP for
//! its $80B AI-infra equity raise — a distinct SEC document).

use ab_glyph::{Font as AbFont, FontRef, PxScale, ScaleFont};
use printpdf::{
    Actions, BorderArray, Color, ColorArray, Line, LinePoint, LinkAnnotation, Op, PaintMode,
    PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Point, Polygon, PolygonRing, Pt, Rect, Rgb,
    TextItem, WindingOrder,
};

const FONT_REGULAR: &[u8] = include_bytes!("/usr/share/fonts/dejavu/DejaVuSans.ttf");
const FONT_BOLD: &[u8] = include_bytes!("/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf");

// A4 landscape in points (1 mm = 2.834645 pt).
const MM: f32 = 2.834_645;
const PAGE_W: f32 = 297.0 * MM; // 841.9
const PAGE_H: f32 = 210.0 * MM; // 595.3
const MARGIN_X: f32 = 28.0;

// ab_glyph slightly under-measures poppler's rendered advance; inflate when
// wrapping so a line never overflows its cell.
const WRAP_FUDGE: f32 = 1.14;

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(Rgb::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, None))
}

struct Pdf<'a> {
    ops: Vec<Op>,
    reg: PdfFontHandle,
    bold: PdfFontHandle,
    reg_ab: FontRef<'a>,
    bold_ab: FontRef<'a>,
}

impl<'a> Pdf<'a> {
    fn width(&self, text: &str, bold: bool, size: f32) -> f32 {
        let font = if bold { &self.bold_ab } else { &self.reg_ab };
        let scaled = font.as_scaled(PxScale::from(size));
        let mut w = 0.0f32;
        let mut prev = None;
        for c in text.chars() {
            let gid = font.glyph_id(c);
            if let Some(p) = prev {
                w += scaled.kern(font.glyph_id(p), gid);
            }
            w += scaled.h_advance(gid);
            prev = Some(c);
        }
        w
    }

    fn wrap(&self, text: &str, bold: bool, size: f32, max_w: f32) -> Vec<String> {
        let mut out = Vec::new();
        for segment in text.split('\n') {
            let mut line = String::new();
            for word in segment.split_whitespace() {
                let cand = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{} {}", line, word)
                };
                if self.width(&cand, bold, size) * WRAP_FUDGE <= max_w || line.is_empty() {
                    line = cand;
                } else {
                    out.push(line);
                    line = word.to_string();
                }
            }
            out.push(line);
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// One left-aligned line at absolute baseline `by` (from page bottom).
    /// If `url` is set, the line is drawn as an underlined hyperlink.
    fn line(&mut self, x: f32, by: f32, text: &str, bold: bool, size: f32, col: Color, url: Option<&str>) {
        let handle = if bold { self.bold.clone() } else { self.reg.clone() };
        self.ops.push(Op::StartTextSection);
        self.ops.push(Op::SetFont { font: handle, size: Pt(size) });
        self.ops.push(Op::SetFillColor { col: col.clone() });
        self.ops.push(Op::SetTextCursor { pos: Point { x: Pt(x), y: Pt(by) } });
        self.ops.push(Op::ShowText { items: vec![TextItem::Text(text.to_string())] });
        self.ops.push(Op::EndTextSection);

        if let Some(url) = url {
            // ab_glyph under-measures poppler's rendering (see WRAP_FUDGE); widen
            // the underline + click box so they span the whole visible label.
            let w = self.width(text, bold, size) * WRAP_FUDGE;
            self.ops.push(Op::SetOutlineColor { col: col.clone() });
            self.ops.push(Op::SetOutlineThickness { pt: Pt(0.5) });
            self.ops.push(Op::DrawLine {
                line: Line {
                    points: vec![
                        LinePoint { p: Point { x: Pt(x), y: Pt(by - 1.3) }, bezier: false },
                        LinePoint { p: Point { x: Pt(x + w), y: Pt(by - 1.3) }, bezier: false },
                    ],
                    is_closed: false,
                },
            });
            self.ops.push(Op::LinkAnnotation {
                link: LinkAnnotation::new(
                    Rect {
                        x: Pt(x),
                        y: Pt(by - 2.5),
                        width: Pt(w),
                        height: Pt(size + 2.5),
                        mode: None,
                        winding_order: None,
                    },
                    Actions::Uri(url.to_string()),
                    Some(BorderArray::Solid([0.0, 0.0, 0.0])),
                    Some(ColorArray::Transparent),
                    None,
                ),
            });
        }
    }

    /// Filled rectangle given lower-left (x, y) from page bottom.
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        self.ops.push(Op::SetFillColor { col });
        self.ops.push(Op::DrawPolygon {
            polygon: Polygon {
                rings: vec![PolygonRing {
                    points: vec![
                        LinePoint { p: Point { x: Pt(x), y: Pt(y) }, bezier: false },
                        LinePoint { p: Point { x: Pt(x + w), y: Pt(y) }, bezier: false },
                        LinePoint { p: Point { x: Pt(x + w), y: Pt(y + h) }, bezier: false },
                        LinePoint { p: Point { x: Pt(x), y: Pt(y + h) }, bezier: false },
                    ],
                }],
                mode: PaintMode::Fill,
                winding_order: WindingOrder::NonZero,
            },
        });
    }

    fn seg(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: Color) {
        self.ops.push(Op::SetOutlineColor { col });
        self.ops.push(Op::SetOutlineThickness { pt: Pt(thick) });
        self.ops.push(Op::DrawLine {
            line: Line {
                points: vec![
                    LinePoint { p: Point { x: Pt(x0), y: Pt(y0) }, bezier: false },
                    LinePoint { p: Point { x: Pt(x1), y: Pt(y1) }, bezier: false },
                ],
                is_closed: false,
            },
        });
    }

    /// Emit a left-aligned, word-wrapped paragraph starting at baseline `top`
    /// (from page top); returns the `top` just past the last line.
    fn paragraph(&mut self, x: f32, top: f32, text: &str, size: f32, col: Color, max_w: f32) -> f32 {
        let by = |t: f32| PAGE_H - t;
        let lines = self.wrap(text, false, size, max_w);
        let mut y = top;
        for ln in &lines {
            self.line(x, by(y), ln, false, size, col.clone(), None);
            y += size + 2.4;
        }
        y
    }

    /// Render a self-contained table (header band + alternating rows + grid)
    /// at absolute `top` (from page top). Each cell is (text, bold, color,
    /// optional link URL). Returns the `top` coordinate of the table's bottom.
    #[allow(clippy::too_many_arguments)]
    fn draw_table(
        &mut self,
        x: f32,
        top: f32,
        widths: &[f32],
        headers: &[&str],
        rows: &[Vec<(String, bool, Color, Option<String>)>],
        pal: &Pal,
        cell: f32,
        head: f32,
        lh: f32,
        pad_x: f32,
        pad_y: f32,
    ) -> f32 {
        let by = |t: f32| PAGE_H - t;
        let table_w: f32 = widths.iter().sum();
        let ncol = widths.len();

        let head_wrap: Vec<Vec<String>> = headers
            .iter()
            .enumerate()
            .map(|(i, h)| self.wrap(h, true, head, widths[i] - pad_x * 2.0))
            .collect();
        let head_lines = head_wrap.iter().map(|l| l.len()).max().unwrap_or(1) as f32;
        let head_h = head_lines * lh + pad_y * 2.0;

        let row_wrap: Vec<Vec<Vec<String>>> = rows
            .iter()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, (t, b, _, _))| self.wrap(t, *b, cell, widths[i] - pad_x * 2.0))
                    .collect()
            })
            .collect();
        let row_h: Vec<f32> = row_wrap
            .iter()
            .map(|r| r.iter().map(|c| c.len()).max().unwrap_or(1) as f32 * lh + pad_y * 2.0)
            .collect();
        let table_h = head_h + row_h.iter().sum::<f32>();

        // Fills
        self.fill_rect(x, by(top + head_h), table_w, head_h, pal.header_bg.clone());
        let mut ry = top + head_h;
        for (i, h) in row_h.iter().enumerate() {
            let c = if i % 2 == 0 { pal.row_a.clone() } else { pal.row_b.clone() };
            self.fill_rect(x, by(ry + h), table_w, *h, c);
            ry += h;
        }
        // Header text
        let mut cx = x;
        for (i, lines) in head_wrap.iter().enumerate() {
            for (li, ln) in lines.iter().enumerate() {
                self.line(cx + pad_x, by(top + pad_y + head + li as f32 * lh), ln, true, head, pal.header_fg.clone(), None);
            }
            cx += widths[i];
        }
        // Row text
        let mut ry = top + head_h;
        for (ri, r) in rows.iter().enumerate() {
            let mut cx = x;
            for (i, (_, b, col, url)) in r.iter().enumerate() {
                for (li, ln) in row_wrap[ri][i].iter().enumerate() {
                    self.line(cx + pad_x, by(ry + pad_y + cell + li as f32 * lh), ln, *b, cell, col.clone(), url.as_deref());
                }
                cx += widths[i];
            }
            ry += row_h[ri];
        }
        // Grid
        let g_top = by(top);
        let g_bot = by(top + table_h);
        let mut vx = x;
        self.seg(vx, g_top, vx, g_bot, 0.8, pal.outer.clone());
        for i in 0..ncol {
            vx += widths[i];
            let last = i == ncol - 1;
            self.seg(vx, g_top, vx, g_bot, if last { 0.8 } else { 0.5 }, if last { pal.outer.clone() } else { pal.border.clone() });
        }
        self.seg(x, g_top, x + table_w, g_top, 0.8, pal.outer.clone());
        let yh = top + head_h;
        self.seg(x, by(yh), x + table_w, by(yh), 0.8, pal.outer.clone());
        let mut ry = yh;
        for (i, h) in row_h.iter().enumerate() {
            ry += h;
            let last = i == row_h.len() - 1;
            self.seg(x, by(ry), x + table_w, by(ry), if last { 0.8 } else { 0.5 }, if last { pal.outer.clone() } else { pal.border.clone() });
        }
        top + table_h
    }
}

struct Row {
    company: &'static str,
    cost_gw: &'static str,
    operational: &'static str,
    planned: &'static str,
    capex: &'static str,
    /// (label, url) links shown beneath the capex figure (usually one).
    links: &'static [(&'static str, &'static str)],
    sites: &'static str,
    notes: &'static str,
}

/// Shared palette passed to `Pdf::draw_table`.
struct Pal {
    header_bg: Color,
    header_fg: Color,
    row_a: Color,
    row_b: Color,
    border: Color,
    outer: Color,
}

/// One public company's SEC figures (page 2): FY24/FY25 annual capex plus the
/// latest filing (FY2026 10-K for Microsoft/Oracle, Q3-2026 10-Q / 6-K otherwise).
struct Sec {
    company: &'static str,
    capex24: &'static str,
    capex25: &'static str,
    /// Capex for the latest reported period (FY26 or 9M-2026).
    latest: &'static str,
    /// Capex guidance stated in the latest filing / earnings release.
    guide: &'static str,
    ppe: &'static str,
    ocf: &'static str,
    ratio: &'static str,
    leases: &'static str,
    /// (label, url) of the annual filing — "10-K ↗", "20-F ↗" (Nebius), "424B4 ↗" (SpaceX prospectus).
    annual: (&'static str, &'static str),
    /// (label, url) of the latest filing — "10-Q ↗", "6-K ↗" (Nebius), "10-K ↗" (MSFT/ORCL FY26).
    recent: (&'static str, &'static str),
}

// Latest annual reports. Microsoft (FY ends June) and Oracle (FY ends May) have
// filed FY2026 10-Ks; the calendar-year filers' latest annual is still FY2025.
const AMZN: &str = "https://www.sec.gov/Archives/edgar/data/1018724/000101872426000004/amzn-20251231.htm";
const MSFT: &str = "https://www.sec.gov/Archives/edgar/data/789019/000119312526323660/msft-20260630.htm";
const GOOG: &str = "https://www.sec.gov/Archives/edgar/data/1652044/000165204426000018/goog-20251231.htm";
const GOOG_FWP: &str = "https://www.sec.gov/Archives/edgar/data/1652044/000119312526251733/d160205dfwp.htm";
const META: &str = "https://www.sec.gov/Archives/edgar/data/1326801/000162828026003942/meta-20251231.htm";
const ORCL: &str = "https://www.sec.gov/Archives/edgar/data/1341439/000119312526277521/orcl-20260531.htm";
// Nebius is a foreign private issuer — files Form 20-F (US GAAP), not 10-K.
const NBIS: &str = "https://www.sec.gov/Archives/edgar/data/1513845/000110465926052948/nbis-20251231x20f.htm";
const CRWV: &str = "https://www.sec.gov/Archives/edgar/data/1769628/000176962826000104/crwv-20251231.htm";
// Latest interim filings (as of Dec 2026): Q3-2026 10-Qs (Q1 FY27 for MSFT/ORCL).
const AMZN_Q: &str = "https://www.sec.gov/Archives/edgar/data/1018724/000101872426000040/amzn-20260930.htm";
const MSFT_Q: &str = "https://www.sec.gov/Archives/edgar/data/789019/000119312526436133/msft-20260930.htm";
const GOOG_Q: &str = "https://www.sec.gov/Archives/edgar/data/1652044/000165204426000084/goog-20260930.htm";
const META_Q: &str = "https://www.sec.gov/Archives/edgar/data/1326801/000162828026066773/meta-20260930.htm";
const ORCL_Q: &str = "https://www.sec.gov/Archives/edgar/data/1341439/000119312526389274/orcl-20260831.htm";
const CRWV_Q: &str = "https://www.sec.gov/Archives/edgar/data/1769628/000176962826000465/crwv-20260930.htm";
// Nebius furnishes quarterly financials on Form 6-K (Ex. 99.2 = condensed financial statements).
const NBIS_Q: &str = "https://www.sec.gov/Archives/edgar/data/1513845/000110465926126238/nbis-ex99d2.htm";
// SpaceX (xAI merged in; "SI" segment) — public since the Jun 2026 IPO.
const SPCX_Q: &str = "https://www.sec.gov/Archives/edgar/data/1181412/000162828026066880/spcx-20260930.htm";
// SpaceX final IPO prospectus (424B4, 12 Jun 2026) — FY2023–25 audited cash flows.
const SPCX_424: &str = "https://www.sec.gov/Archives/edgar/data/1181412/000162828026042639/spaceexplorationtechnologi.htm";
// CoreWeave Q3-2026 earnings release (8-K Ex. 99.1): active / contracted power.
const CRWV_PR: &str = "https://www.sec.gov/Archives/edgar/data/1769628/000176962826000461/coreweave3q26earningspress.htm";
// Behind-the-meter / off-grid build-out: press/analyst, not in any SEC filing.
const CLEANVIEW: &str = "https://cleanview.co/reports/behind-the-meter-data-centers";
// SpaceX IPO Free Writing Prospectus (Rule 433, File 333-296070, filed 5 Jun 2026):
// discloses the Google Cloud Service Agreement — $920M/mo, ~110k Nvidia GPUs,
// Oct 2026–Jun 2029. The first xAI/SpaceX compute contract to appear in an SEC filing.
const SPACEX_FWP: &str = "https://www.sec.gov/Archives/edgar/data/1181412/000162828026041150/spacexagreementfwp.htm";
// SpaceX FWP of 8 Jun 2026: attaches the BaFin-approved EU retail prospectus, which
// discloses Colossus I+II ≈1.0 GW of compute power (C1 first cluster ~100k H100/~130 MW
// in 122 days; C2 first cluster ~110k GB200/~210 MW in 91 days; ≥220k GB300/>400 MW next)
// — the first GW capacity figure for xAI in an SEC-filed document.
const SPACEX_EU_FWP: &str = "https://www.sec.gov/Archives/edgar/data/1181412/000162828026041365/eu_interviewtranscript06.htm";
const OPENAI: &str = "https://openai.com/index/five-new-stargate-sites/";
const ANTHROPIC: &str = "https://www.anthropic.com/news/anthropic-invests-50-billion-in-american-ai-infrastructure";

fn main() {
    let mut warns = Vec::new();
    let reg = printpdf::ParsedFont::from_bytes(FONT_REGULAR, 0, &mut warns).expect("reg");
    let bold = printpdf::ParsedFont::from_bytes(FONT_BOLD, 0, &mut warns).expect("bold");
    let mut doc = PdfDocument::new("Data Center Power Capacity — Operational vs. Planned, with SEC Capex");
    let reg_id = doc.add_font(&reg);
    let bold_id = doc.add_font(&bold);
    let mut pdf = Pdf {
        ops: Vec::new(),
        reg: PdfFontHandle::External(reg_id),
        bold: PdfFontHandle::External(bold_id),
        reg_ab: FontRef::try_from_slice(FONT_REGULAR).unwrap(),
        bold_ab: FontRef::try_from_slice(FONT_BOLD).unwrap(),
    };

    // Palette
    let header_bg = rgb(30, 58, 95);
    let header_fg = rgb(255, 255, 255);
    let row_a = rgb(255, 255, 255);
    let row_b = rgb(237, 242, 248);
    let ink = rgb(30, 41, 59);
    let company_c = rgb(12, 74, 110);
    let capex_c = rgb(21, 101, 52);
    let site_c = rgb(55, 48, 107);
    let note_c = rgb(71, 85, 105);
    let link_c = rgb(13, 71, 161);
    let border = rgb(203, 213, 225);
    let outer = rgb(148, 163, 184);
    let title_c = rgb(15, 23, 42);
    let gray = rgb(100, 116, 139);

    let headers = [
        "Company",
        "Operational (GW)",
        "Planned / Under Construction",
        "Capex (SEC) FY25 → latest",
        "Est. $/GW (flagship)",
        "Key Sites & Power (location · GW)",
        "Key Notes",
    ];
    let col_w = [70.0f32, 84.0, 104.0, 80.0, 64.0, 188.0, 196.0]; // sum = 786
    let table_w: f32 = col_w.iter().sum();
    let table_x = (PAGE_W - table_w) / 2.0;

    let rows = [
        Row {
            company: "Amazon (AWS)",
            operational: "~10–15+ GW (global est.)",
            planned: "Multi-GW additions ongoing (on track to ~2× capacity by 2027)",
            capex: "$131.8B FY25\n$175.7B 9M-26",
            cost_gw: "~$5–6B/GW (facility)",
            links: &[("10-K ↗", AMZN), ("10-Q ↗", AMZN_Q)],
            sites: "New Carlisle, IN ($11–15B; ~2.4 GW; ~500k AWS Trainium2 — Project Rainier) · N. Virginia (~2.75 GW; $35B through 2040)",
            notes: "Q3 10-Q: 2026 cash capex ~$220B; AWS-led backlog ~$578B (incl. +$100B OpenAI & >$100B Anthropic expansions); $164.9B of leases not yet commenced. LT debt $180.9B (Dec-25: $68.8B).",
        },
        Row {
            company: "Microsoft (Azure)",
            operational: "~5–8+ GW (global est.)",
            planned: "Large pipeline (multi-GW projects)",
            capex: "$64.6B FY25\n$116.0B FY26",
            cost_gw: "~$8B/GW (facility)",
            links: &[("10-K ↗", MSFT), ("10-Q ↗", MSFT_Q)],
            sites: "Fairwater — Wisconsin (~$7.3B; ~0.9 GW, early 2026) · Atlanta (online; GB300 NVL72, Blackwell Ultra) · Fairwater 4 (constr.)",
            notes: "FY26 10-K (Jun-26): capex +80% to $116.0B; $39.4B in Q1 FY27. $364.6B of mostly-datacenter leases not yet commenced (Sep-26). Commercial RPO $677B. FY ends June.",
        },
        Row {
            company: "Google (Cloud)",
            operational: "Several GW (global est.)",
            planned: "Significant expansions (e.g., 1 GW+ demand-response deals)",
            capex: "$91.4B FY25\n$132.0B 9M-26",
            cost_gw: "— (n/d)",
            links: &[("10-K ↗", GOOG), ("10-Q ↗", GOOG_Q), ("FWP ↗", GOOG_FWP)],
            sites: "Global fleet (TPU v7 Ironwood + Nvidia; TPU systems now also sold). $130.5B of data-center & energy leases signed, not yet commenced (Q3 10-Q)",
            notes: "Q3 10-Q: Cloud backlog $560.8B; Cloud revenue +103%. 2026 tech-infra spend to \"significantly increase\". AI-infra financing: $80B equity raise (Jun 2026, incl. $10B Berkshire) — see FWP.",
        },
        Row {
            company: "Meta",
            operational: "Several GW operational",
            planned: "Prometheus ~1 GW (2026); Hyperion →5 GW (2 GW by ~2030)",
            capex: "$69.7B FY25\n$83.1B 9M-26",
            cost_gw: "— (n/d)",
            links: &[("10-K ↗", META), ("10-Q ↗", META_Q)],
            sites: "Prometheus — New Albany, OH (~1 GW, 2026; Blackwell GB200/GB300) · Hyperion — Richland Parish, LA (→5 GW; $27B Blue Owl JV)",
            notes: "Q3 10-Q: 2026 capex $135–145B (10-K said $115–135B). $355.7B of DC / energy leases not yet commenced (thru 2036) — largest of any filer. New share class created to fund AI build-out.",
        },
        Row {
            company: "Oracle (OCI)",
            operational: "~2–3 GW est.; +0.85 GW delivered in Q1 FY27 (8-K)",
            planned: ">10 GW power secured for next 3 yrs; 4.5 GW Stargate deal (OpenAI)",
            capex: "$21.2B FY25\n$55.7B FY26",
            cost_gw: "— (n/d)",
            links: &[("10-K ↗", ORCL), ("10-Q ↗", ORCL_Q)],
            sites: "Abilene, TX (Stargate flagship; ~1.2 GW, →~450k GB200 — built by Crusoe, OCI operates) · Shackelford & Doña Ana Co. · Wisconsin (Vantage) · Michigan",
            notes: "RPO $664B (Aug-26). Q1 FY27 capex $28.5B; 10-Q: FY27 capex to exceed FY26. $288B of DC leases not yet commenced. Reported ~$300B/5-yr OpenAI compute deal. FY ends May.",
        },
        Row {
            company: "CoreWeave (CRWV)",
            operational: "~1.7 GW active (Q3-26; >1.85 GW by YE-26)",
            planned: ">4.6 GW contracted (1.3 GW international) — heavily leased",
            capex: "$10.31B FY25\n$23.6B 9M-26",
            cost_gw: "— (n/d)",
            links: &[("10-K ↗", CRWV), ("10-Q ↗", CRWV_Q)],
            sites: "Leased data centers (US + Europe; India, Indonesia, Spain contracted). First to deploy GB300 NVL72; first Vera Rubin NVL72 bring-up (Jun 2026, with Dell)",
            notes: "Neocloud — rents Nvidia GPU capacity; leases its DCs. Debt $46.9B (Dec-25: $21.4B). Backlog ~$132.5B. 2026 capex guide $37–39B. 9M-26 net loss $2.1B. $47.4B leases not yet commenced. Power: Q3 8-K release.",
        },
        Row {
            company: "xAI (SpaceX \"SI\")",
            operational: "1.7 GW nameplate compute (SpaceX 10-Q, Sep-26; 1.4 GW Jun, 0.6 GW a year earlier)",
            planned: "Colossus II build-out continuing (≥220k GB300 / >400 MW phase)",
            capex: "SI seg.: $40.0B 9M-26",
            cost_gw: "~$9–15B/GW (all-in)",
            links: &[("10-Q ↗", SPCX_Q), ("FWP ↗", SPACEX_FWP)],
            sites: "Memphis, TN — Colossus 1 (~0.3 GW; ~230k GPUs; first 100k H100 / ~130 MW in 122 days) + Colossus 2 (first 110k GB200 / ~210 MW in 91 days; ≥220k GB300 / >400 MW next); power hub in Southaven, MS",
            notes: "Now SEC-reported: xAI is SpaceX's \"SI\" segment (IPO Jun 2026). Q3 SI infra revenue $7.0B — Anthropic $1.25B/mo + Google $920M/mo compute leases (FWP); one SI customer = 34.5% of Q3 revenue. SpaceX backlog $63.0B.",
        },
        Row {
            company: "Nebius (NBIS)",
            operational: "~0.5 GW connected (→0.8–1 GW by end-2026)",
            planned: ">3.5 GW contracted (→>4 GW by end-2026); >75% owned",
            capex: "$4.07B FY25\n$15.4B 9M-26",
            cost_gw: "— (n/d)",
            links: &[("20-F ↗", NBIS), ("6-K ↗", NBIS_Q)],
            sites: "Owned ~3 GW / 5 sites: Independence, MO (1.2 GW) · Vineland, NJ (Microsoft) · Pennsylvania (→1.2 GW, 2027) · Alabama (2027) · Finland (310 MW). GB300 NVL72; early Vera Rubin",
            notes: "Neocloud — rents Nvidia GPU capacity. Meta up to $27B/5 yr; Microsoft up to $19.4B. RPO $38.7B (Q3 6-K; 20-F: $21.3B). 9M-26 OCF $4.2B on $7.8B customer prepayments; $10.1B convertibles raised 2026.",
        },
        Row {
            company: "OpenAI",
            operational: "~0.3 GW (Stargate Abilene) + Azure",
            planned: "Stargate ~7–10 GW planned ($500B); 4.5 GW Oracle deal",
            capex: "Private",
            cost_gw: "~$50B/GW (all-in)",
            links: &[("source ↗", OPENAI)],
            sites: "Abilene, TX (→1.2 GW; ~0.3 GW live; 450k GB200) · Shackelford Co., TX · Doña Ana Co., NM · Lordstown, OH · Wisconsin · UAE",
            notes: "Stargate JV with SoftBank & Oracle (+ CoreWeave). Targets ~10 GW / $500B by 2029. Amazon 10-Q: AWS commitment expanded by $100B over 8 yrs (Q1 2026).",
        },
        Row {
            company: "Anthropic",
            operational: "Limited owned (partner access)",
            planned: "Multi-GW via partners (1+ GW coming 2026–2027)",
            capex: "Private",
            cost_gw: "— (n/d)",
            links: &[("source ↗", ANTHROPIC)],
            sites: "Fluidstack: Abernathy, TX (~168 MW) · Lake Mariner, NY (~360 MW). Partners: AWS Trainium2 (~500k→1M), Google TPU v7 (≤1M), Azure (Nvidia), xAI Colossus 1",
            notes: "$50B US infrastructure plan. Amazon 10-Q: AWS commitment expanded by >$100B over 10 yrs (Q2 2026). Leases xAI compute at $1.25B/mo (SpaceX FWP).",
        },
    ];

    // ---- Title ----
    let mut top = 24.0f32; // baseline distance from page top
    let by = |t: f32| PAGE_H - t;
    pdf.line(MARGIN_X, by(top), "Data Center Power Capacity (GW) — Operational vs. Planned, with SEC Capex", true, 15.0, title_c.clone(), None);
    top += 15.0;
    pdf.line(MARGIN_X, by(top), "SEC figures as of Dec 2026 (FY2025 10-K + latest 10-Q / FY2026 10-K) · GW press estimates mid-2026 unless marked SEC · rows by est. operational GW", false, 9.0, gray.clone(), None);
    top += 12.0;

    // ---- Table geometry ----
    let cell = 7.3f32;
    let head = 7.6f32;
    let lh = 9.0f32; // line height
    let pad_x = 4.0f32;
    let pad_y = 4.5f32;
    // Page 1 carries the most text: draw it slightly tighter than pages 2–5.
    let (cell1, lh1, pad_y1) = (6.8f32, 8.2f32, 3.4f32);
    let table_top = top + 6.0;

    // Header height (wrap header titles too).
    let header_wrapped: Vec<Vec<String>> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| pdf.wrap(h, true, head, col_w[i] - pad_x * 2.0))
        .collect();
    let header_lines = header_wrapped.iter().map(|l| l.len()).max().unwrap_or(1) as f32;
    let header_h = header_lines * lh1 + pad_y1 * 2.0;

    // Pre-wrap each data cell1; row height from the tallest cell1.
    let costgw_c = rgb(146, 64, 14);
    let col_color = [
        company_c.clone(),
        ink.clone(),
        ink.clone(),
        capex_c.clone(),
        costgw_c.clone(),
        site_c.clone(),
        note_c.clone(),
    ];
    let col_bold = [true, false, false, true, true, false, false];

    let mut row_data: Vec<([Vec<String>; 7], f32)> = Vec::new();
    for r in &rows {
        let texts = [r.company, r.operational, r.planned, r.capex, r.cost_gw, r.sites, r.notes];
        let wrapped: [Vec<String>; 7] = std::array::from_fn(|i| {
            pdf.wrap(texts[i], col_bold[i], cell1, col_w[i] - pad_x * 2.0)
        });
        // capex cell1 also carries link lines beneath the figure.
        let capex_lines = wrapped[3].len() + r.links.len();
        let max_lines = wrapped
            .iter()
            .enumerate()
            .map(|(i, w)| if i == 3 { capex_lines } else { w.len() })
            .max()
            .unwrap_or(1) as f32;
        let h = max_lines * lh1 + pad_y1 * 2.0;
        row_data.push((wrapped, h));
    }
    let table_h = header_h + row_data.iter().map(|(_, h)| h).sum::<f32>();

    // ---- Draw fills (header + alternating rows) ----
    pdf.fill_rect(table_x, by(table_top + header_h), table_w, header_h, header_bg.clone());
    let mut ry = table_top + header_h;
    for (i, (_, h)) in row_data.iter().enumerate() {
        let c = if i % 2 == 0 { row_a.clone() } else { row_b.clone() };
        pdf.fill_rect(table_x, by(ry + h), table_w, *h, c);
        ry += h;
    }

    // ---- Header text ----
    {
        let mut cx = table_x;
        for (i, lines) in header_wrapped.iter().enumerate() {
            for (li, ln) in lines.iter().enumerate() {
                let bl = by(table_top + pad_y1 + head + li as f32 * lh1);
                pdf.line(cx + pad_x, bl, ln, true, head, header_fg.clone(), None);
            }
            cx += col_w[i];
        }
    }

    // ---- Row text ----
    let mut ry = table_top + header_h;
    for (ri, r) in rows.iter().enumerate() {
        let (wrapped, h) = &row_data[ri];
        let mut cx = table_x;
        for i in 0..7 {
            for (li, ln) in wrapped[i].iter().enumerate() {
                let bl = by(ry + pad_y1 + cell1 + li as f32 * lh1);
                pdf.line(cx + pad_x, bl, ln, col_bold[i], cell1, col_color[i].clone(), None);
            }
            // Links under the capex figure.
            if i == 3 {
                let base = wrapped[3].len();
                for (k, (label, url)) in r.links.iter().enumerate() {
                    let bl = by(ry + pad_y1 + cell1 + (base + k) as f32 * lh1);
                    pdf.line(cx + pad_x, bl, label, false, cell1, link_c.clone(), Some(url));
                }
            }
            cx += col_w[i];
        }
        ry += *h;
    }

    // ---- Grid lines ----
    let t_top = by(table_top);
    let t_bot = by(table_top + table_h);
    // verticals
    let mut vx = table_x;
    pdf.seg(vx, t_top, vx, t_bot, 0.8, outer.clone());
    for i in 0..7 {
        vx += col_w[i];
        let c = if i == 6 { outer.clone() } else { border.clone() };
        pdf.seg(vx, t_top, vx, t_bot, if i == 6 { 0.8 } else { 0.5 }, c);
    }
    // horizontals
    pdf.seg(table_x, t_top, table_x + table_w, t_top, 0.8, outer.clone());
    let yh = table_top + header_h;
    pdf.seg(table_x, by(yh), table_x + table_w, by(yh), 0.8, outer.clone());
    let mut ry = yh;
    for (i, (_, h)) in row_data.iter().enumerate() {
        ry += h;
        let last = i == row_data.len() - 1;
        pdf.seg(table_x, by(ry), table_x + table_w, by(ry), if last { 0.8 } else { 0.5 }, if last { outer.clone() } else { border.clone() });
    }

    // ---- Footer ----
    let fw1 = PAGE_W - 2.0 * MARGIN_X;
    let mut foot = table_top + table_h + 14.0;
    foot = pdf.paragraph(MARGIN_X, foot, "Capex = purchases of property & equipment: FY2025 from the annual 10-K (20-F for Nebius); \"latest\" = FY2026 10-K for Microsoft (FY ends Jun) & Oracle (May), else nine months to 30 Sep 2026 (9M-26) from the Q3 10-Q (6-K for Nebius). xAI = SpaceX's SI segment capex. Click a link in the Capex column to open the filing. GW figures are press/analyst-sourced except where marked: SpaceX (xAI) reports \"nameplate compute\" in its 10-Q, CoreWeave and Oracle state power in 8-K earnings releases.", 7.2, gray.clone(), fw1) + 2.0;
    pdf.paragraph(MARGIN_X, foot, "Est. $/GW = flagship-project cost ÷ that project's power. \"facility\" excludes IT (industry ~$8–12B/GW); \"all-in\" includes GPUs/servers (~$35–60B/GW; Nvidia cites $50–60B). \"n/d\" = no per-project cost disclosed. Press/analyst-derived, not an SEC figure.", 7.2, gray.clone(), fw1);

    // Page 1 done — capture its ops.
    let page1 = PdfPage::new(printpdf::Mm(297.0), printpdf::Mm(210.0), std::mem::take(&mut pdf.ops));

    // ===================== PAGE 2: SEC financials =====================
    let pal = Pal {
        header_bg: header_bg.clone(),
        header_fg: header_fg.clone(),
        row_a: row_a.clone(),
        row_b: row_b.clone(),
        border: border.clone(),
        outer: outer.clone(),
    };
    // Sorted by FY2025 capex, descending. "Latest" = FY2026 (MSFT/ORCL) or 9M-2026.
    let secs = [
        Sec { company: "Amazon (AWS)", capex24: "$83.0B", capex25: "$131.8B", latest: "$175.7B  9M-26",
              guide: "~$220B (2026)", ppe: "$508.9B  (+43%)", ocf: "$113.8B  9M-26", ratio: "154%",
              leases: "$164.9B", annual: ("10-K ↗", AMZN), recent: ("10-Q ↗", AMZN_Q) },
        Sec { company: "Alphabet (Google)", capex24: "$52.5B", capex25: "$91.4B", latest: "$132.0B  9M-26",
              guide: "\"significantly increase\" vs 2025", ppe: "$372.8B  (+51%)", ocf: "$127.2B  9M-26", ratio: "104%",
              leases: "$130.5B  (DCs + energy, 2026–31)", annual: ("10-K ↗", GOOG), recent: ("10-Q ↗", GOOG_Q) },
        Sec { company: "Meta Platforms", capex24: "$37.3B", capex25: "$69.7B", latest: "$83.1B  9M-26",
              guide: "$135–145B (2026)", ppe: "$253.2B  (+44%)", ocf: "$96.9B  9M-26", ratio: "86%",
              leases: "$355.7B  (DCs + energy, thru 2036)", annual: ("10-K ↗", META), recent: ("10-Q ↗", META_Q) },
        Sec { company: "Microsoft (Azure)", capex24: "$44.5B", capex25: "$64.6B", latest: "$116.0B  FY26 (Jun)",
              guide: "Q1 FY27: $39.4B", ppe: "$313.1B FY26 (+53%); $346.8B Sep-26", ocf: "$182.9B  FY26", ratio: "63%",
              leases: "$364.6B  (Sep-26; Jun-26 $329.1B)", annual: ("10-K ↗", MSFT), recent: ("10-Q ↗", MSFT_Q) },
        Sec { company: "Oracle (OCI)", capex24: "$6.9B", capex25: "$21.2B", latest: "$55.7B  FY26 (May)",
              guide: "FY27 > FY26 (Q1: $28.5B)", ppe: "$100.0B FY26 (+130%); $127.8B Aug-26", ocf: "$32.0B  FY26", ratio: "174%",
              leases: "$288B  (Aug-26; May-26 $260B)", annual: ("10-K ↗", ORCL), recent: ("10-Q ↗", ORCL_Q) },
        Sec { company: "SpaceX (incl. xAI)", capex24: "$11.2B", capex25: "$20.7B", latest: "$48.1B  9M-26 ($40.0B SI)",
              guide: "—  (not stated)", ppe: "$89.5B  (+110%)", ocf: "$13.1B  9M-26", ratio: "367%",
              leases: "n/d  (backlog $63.0B)", annual: ("424B4 ↗", SPCX_424), recent: ("10-Q ↗", SPCX_Q) },
        Sec { company: "CoreWeave (CRWV)", capex24: "$8.70B", capex25: "$10.31B", latest: "$23.6B  9M-26",
              guide: "$37–39B (2026)", ppe: "$56.8B  (+86%)", ocf: "$5.64B  9M-26", ratio: "418%",
              leases: "$47.4B  (+807 MW variable-rent sites)", annual: ("10-K ↗", CRWV), recent: ("10-Q ↗", CRWV_Q) },
        Sec { company: "Nebius (NBIS)", capex24: "$0.81B", capex25: "$4.07B", latest: "$15.4B  9M-26",
              guide: "—  (not in 6-K)", ppe: "$19.3B  (+249%)", ocf: "$4.23B  9M-26", ratio: "365%",
              leases: "$13.9B", annual: ("20-F ↗", NBIS), recent: ("6-K ↗", NBIS_Q) },
    ];
    let s_head = [
        "Company",
        "Capex FY24",
        "Capex FY25",
        "Capex latest (FY26 / 9M-26)",
        "Capex guidance (latest filing)",
        "PP&E net, latest (Δ vs FY25 end)",
        "Op. cash flow (same period)",
        "Capex ÷ OCF",
        "Leases not yet commenced (latest; mostly DCs)",
        "Annual",
        "Latest",
    ];
    let s_w = [82.0f32, 52.0, 54.0, 84.0, 86.0, 100.0, 70.0, 48.0, 120.0, 46.0, 44.0]; // 786
    let s_x = (PAGE_W - s_w.iter().sum::<f32>()) / 2.0;

    let mut t2 = 24.0f32;
    pdf.line(MARGIN_X, by(t2), "SEC Financials — AI Data-Center Capex & Commitments (FY2025 → latest filing)", true, 15.0, title_c.clone(), None);
    t2 += 15.0;
    t2 = pdf.paragraph(MARGIN_X, t2, "From each company's filings on SEC EDGAR as of Dec 2026: audited FY2024–25 annual capex (10-K; 20-F for Nebius; IPO prospectus for SpaceX) plus the latest period — Microsoft's and Oracle's FY2026 10-Ks, everyone else's Q3-2026 10-Q (6-K for Nebius). Sorted by FY2025 capex. OpenAI and Anthropic file nothing; xAI now reports inside SpaceX.", 9.0, gray.clone(), PAGE_W - 2.0 * MARGIN_X) + 2.0;

    let s_rows: Vec<Vec<(String, bool, Color, Option<String>)>> = secs
        .iter()
        .map(|s| {
            vec![
                (s.company.to_string(), true, company_c.clone(), None),
                (s.capex24.to_string(), false, ink.clone(), None),
                (s.capex25.to_string(), true, ink.clone(), None),
                (s.latest.to_string(), true, capex_c.clone(), None),
                (s.guide.to_string(), false, ink.clone(), None),
                (s.ppe.to_string(), true, ink.clone(), None),
                (s.ocf.to_string(), false, ink.clone(), None),
                (s.ratio.to_string(), true, capex_c.clone(), None),
                (s.leases.to_string(), false, site_c.clone(), None),
                (s.annual.0.to_string(), true, link_c.clone(), Some(s.annual.1.to_string())),
                (s.recent.0.to_string(), true, link_c.clone(), Some(s.recent.1.to_string())),
            ]
        })
        .collect();
    let s_bottom = pdf.draw_table(s_x, t2 + 6.0, &s_w, &s_head, &s_rows, &pal, cell, head, lh, pad_x, pad_y);

    // Footnotes (word-wrapped)
    let fw = PAGE_W - 2.0 * MARGIN_X;
    let mut f2 = s_bottom + 14.0;
    f2 = pdf.paragraph(MARGIN_X, f2, "FY = fiscal year (Microsoft's ends June 30, Oracle's May 31; Amazon, Alphabet, Meta, SpaceX, CoreWeave & Nebius end December 31). 9M-26 = nine months to 30 Sep 2026 (unaudited 10-Q / 6-K). Capex = purchases of property & equipment from the cash-flow statement. Nebius is a foreign private issuer (20-F annual, 6-K quarterly; US GAAP). SpaceX's FY24/25 come from its IPO prospectus (424B4, 12 Jun 2026); its SI segment (xAI + X + Cursor) spent $40.0B of the $48.1B.", 7.2, gray.clone(), fw) + 2.0;
    f2 = pdf.paragraph(MARGIN_X, f2, "PP&E (property, plant & equipment), net = book value of land, buildings, servers and network gear after depreciation, at the latest balance-sheet date (30 Sep 2026 unless stated); Δ is vs. the FY2025 year-end (FY2025 → FY2026 for Microsoft & Oracle). Amazon, Alphabet, Meta & CoreWeave include finance-lease right-of-use assets.", 7.2, gray.clone(), fw) + 2.0;
    f2 = pdf.paragraph(MARGIN_X, f2, "\"Leases not yet commenced\" = signed future lease payments not yet on the balance sheet, mostly data centers (and, for Alphabet & Meta, energy infrastructure). They roughly tripled in nine months: Meta $103.8B → $355.7B, Microsoft $92.7B → $364.6B, Oracle $43.4B → $288B, Alphabet $58.5B → $130.5B, Amazon $96.4B → $164.9B.", 7.2, gray.clone(), fw) + 2.0;
    f2 = pdf.paragraph(MARGIN_X, f2, "Capex ÷ OCF (operating cash flow) shows how much of the cash generated from operations is reinvested in property & equipment. Above 100% the build-out is debt/equity-financed: Amazon's long-term debt rose from $68.8B to $180.9B in 2026; Alphabet (104%) raised $80B of equity; Oracle (174%) and SpaceX (367%) borrow and draw on IPO proceeds.", 7.2, gray.clone(), fw) + 2.0;
    pdf.paragraph(MARGIN_X, f2, "Read leverage, not just the ratio: the neoclouds now look alike (CoreWeave 418%, Nebius 365%) but differ underneath. CoreWeave carries $46.9B of debt and a $2.1B 9M net loss; Nebius's $4.2B OCF is mostly $7.8B of customer prepayments, it is profitable (9M net income $0.39B) and funds itself with $10.1B of 2026 convertibles.", 7.2, site_c.clone(), fw);

    // Page 2 done (SEC financials) — capture its ops.
    let page2 = PdfPage::new(printpdf::Mm(297.0), printpdf::Mm(210.0), std::mem::take(&mut pdf.ops));

    // ===================== PAGE 3: PP&E composition — compute/servers vs. real estate =====================
    let mut t3 = 24.0f32;
    pdf.line(MARGIN_X, by(t3), "Where the capital sits — compute/servers vs. real estate (latest annual gross PP&E)", true, 15.0, title_c.clone(), None);
    t3 += 15.0;
    t3 = pdf.paragraph(MARGIN_X, t3, "The audited equipment-vs-plant split that page 1's $/GW estimates approximate, from each SEC filing's property & equipment note: FY2025 year-end, FY2026 for Microsoft & Oracle, and 30 Sep 2026 (10-Q) for SpaceX, newly public. GPUs sit in the \"compute\" bucket; SEC filings do not isolate GPU spend.", 9.0, gray.clone(), PAGE_W - 2.0 * MARGIN_X) + 2.0;

    let comp_head = [
        "Company",
        "Compute / server equipment (gross)",
        "Real estate (buildings + land)",
        "Construction in progress",
        "Finance-lease ROU (leased)",
        "Source",
    ];
    let comp_w = [110.0f32, 172.0, 152.0, 110.0, 122.0, 120.0]; // 786
    // Ordered by FY2025 capex (matches the table above).
    let comp_cells: [(&str, &str, &str, &str, &str, &str, &str); 8] = [
        ("Amazon (AWS) · FY25", "$172.5B  servers & networking", "$155.1B  land & buildings", "$71.7B", "in land & bldg¹", "10-K \u{2197}", AMZN),
        ("Alphabet (Google) · FY25", "~$122B  \u{2248}60% of tech. infra²", "~$82B DC bldg + $48.3B office²", "$78.6B  not yet in service", "embedded²", "10-K \u{2197}", GOOG),
        ("Meta Platforms · FY25", "$98.0B  servers & network assets", "$59.3B  buildings + land", "$50.5B", "$8.2B", "10-K \u{2197}", META),
        ("Microsoft (Azure) · FY26", "$215.9B  servers, network eq. & sw (FY25: $132.8B)", "$209.6B  bldg + land + leasehold", "\u{2014}³", "$67.3B  (net)", "10-K \u{2197}", MSFT),
        ("Oracle (OCI) · FY26", "$59.6B  computer, network & equip. (FY25: $30.3B)", "$21.3B buildings + $1.3B land", "$40.0B  (mostly DC compute)\u{2074}", "$7.5B  (in PP&E, net)", "10-K \u{2197}", ORCL),
        ("SpaceX (incl. xAI) · Sep-26", "$43.2B  servers & networking (Dec-25: $22.7B)", "$6.3B DC infra + $5.2B land & bldg\u{2077}", "$23.7B  (mostly servers & DC infra)", "n/d\u{2077}", "10-Q \u{2197}", SPCX_Q),
        ("CoreWeave (CRWV) · FY25", "$20.9B  technology (GPU) equip.", "leases its data centers\u{2076}", "$9.38B  construction in progress", "$0.44B fin. / $8.23B op. ROU\u{2076}", "10-K \u{2197}", CRWV),
        ("Nebius (NBIS) · FY25", "$3.12B  server & network equip.", "$0.38B buildings + land", "$2.42B  assets not yet in use", "none\u{2075}  (op. leases only)", "20-F \u{2197}", NBIS),
    ];
    let comp_rows: Vec<Vec<(String, bool, Color, Option<String>)>> = comp_cells
        .iter()
        .map(|(co, compute, re, cip, fl, label, url)| {
            vec![
                (co.to_string(), true, company_c.clone(), None),
                (compute.to_string(), true, capex_c.clone(), None),
                (re.to_string(), false, ink.clone(), None),
                (cip.to_string(), false, ink.clone(), None),
                (fl.to_string(), false, ink.clone(), None),
                (label.to_string(), false, link_c.clone(), Some(url.to_string())),
            ]
        })
        .collect();
    let comp_bottom = pdf.draw_table(s_x, t3 + 4.0, &comp_w, &comp_head, &comp_rows, &pal, cell, head, lh, pad_x, pad_y);

    let mut cf = comp_bottom + 14.0;
    cf = pdf.paragraph(MARGIN_X, cf, "All figures are gross (at cost) from each filing's property & equipment note at the date shown, except finance-lease right-of-use assets (net). Category labels differ by filer; the \"compute\" column is each company's own server/equipment bucket — SEC filings do not isolate GPU spend.", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "¹ Amazon reports land and buildings as one line (finance-lease property included within it) and its PP&E also holds large non-data-center fulfilment/logistics assets (heavy & other equipment $128.9B), so its compute share understates data-center intensity.", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "² Alphabet's 10-K states ~60% of \"technical infrastructure\" ($203.7B) is servers & network equipment (\u{2248}$122B); the rest (\u{2248}$82B) is data-center land/buildings. Office space ($48.3B) is separate; finance-lease ROU is embedded in PP&E, not itemized.", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "³ Microsoft (FY ended June 30, 2026) presents PP&E at cost with no construction-in-progress line ($34.6B committed for building/datacenter construction at fiscal year-end; gross PP&E $431.8B, up from $298.6B); its $67.3B net finance-lease right-of-use assets (FY25: $44.0B) are reported in the leases note, not in the PP&E table.", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "\u{2074} Oracle (FY ended May 31, 2026): gross PP&E $122.7B, more than double FY2025's $59.6B; construction-in-progress (FY25: $16.5B) \"primarily consist[s] of computer equipment to be built and deployed at our data centers\" (10-K), so most of the $40.0B is compute. Finance-lease ROU ($7.5B net) sits inside PP&E, and $260B of data-center leases had not yet commenced ($288B by Aug-26).", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "\u{2075} Nebius (FY2025 20-F, US GAAP): gross PP&E $6.19B. \"Assets not yet in use\" ($2.42B) is its construction-in-progress proxy. It reports operating leases only (ROU $0.92B) — no finance leases — plus ~$9.76B of leases not yet commenced (undiscounted), the SEC-filed proxy for its data-center pipeline.", 7.2, gray.clone(), fw) + 2.0;
    cf = pdf.paragraph(MARGIN_X, cf, "\u{2076} CoreWeave (FY2025 10-K) leases its data centers — operating-lease ROU $8.23B, owning little real estate — so its GAAP finance leases are small ($0.44B). Its leverage is debt, not leases: ~$21.4B of borrowings (GPU-collateralized term loans + 9%+ senior notes), plus $38.5B of leases not yet commenced. FY2025 RPO (backlog) $60.7B; net loss $1.17B, driven by interest on that debt. By Q3-2026: debt $46.9B, backlog ~$132.5B, gross PP&E $64.6B.", 7.2, gray.clone(), fw) + 2.0;
    pdf.paragraph(MARGIN_X, cf, "\u{2077} SpaceX (Q3-2026 10-Q; xAI merged in before the Jun 2026 IPO): gross PP&E $110.0B (Dec-25: $55.3B), of which non-data-center assets are satellites $14.7B, machinery $11.0B, launch sites $3.2B and flight hardware $1.6B; \"land, buildings & improvements\" also covers launch facilities. Construction-in-progress is \"primarily comprised of servers and networking equipment as well as data center infrastructure\". Finance-lease ROU is not broken out in the PP&E note.", 7.2, gray.clone(), fw);

    // Page 3 done (PP&E composition) — capture its ops.
    let page3 = PdfPage::new(printpdf::Mm(297.0), printpdf::Mm(210.0), std::mem::take(&mut pdf.ops));

    // ===================== PAGE 4: private operators (estimates) =====================
    let mut t4 = 24.0f32;
    pdf.line(MARGIN_X, by(t4), "Private operators — GPU/silicon vs. construction, power & land", true, 15.0, title_c.clone(), None);
    t4 += 15.0;
    t4 = pdf.paragraph(MARGIN_X, t4, "OpenAI and Anthropic file no SEC reports; xAI has reported inside SpaceX (\"SI\" segment) since the Jun 2026 IPO, but without a chip-vs-plant split. The figures below are company announcements or press/analyst ESTIMATES — not audited. They are shown apart from the SEC pages on purpose.", 9.0, gray.clone(), PAGE_W - 2.0 * MARGIN_X) + 2.0;

    let priv_head = [
        "Company / flagship",
        "GPUs / silicon",
        "Construction, power & land (plant)",
        "Split basis (press/analyst estimate)",
    ];
    let priv_w = [120.0f32, 196.0, 200.0, 270.0]; // 786
    let priv_cells: [(&str, &str, &str, &str); 3] = [
        (
            "xAI — Colossus (Memphis, TN)",
            "~$18B chips reported for Colossus 2 (~555k Nvidia GB200/GB300); Colossus 1 ~230k H100/H200/GB200",
            "Not separately costed: retrofit of a former Electrolux factory, ~35 on-site gas turbines, Tesla Megapacks, ~1 GW gas plant in Mississippi. Colossus 1 plant ~$6\u{2013}7B class.",
            "~70%+ silicon (inferred — only the chip order is reported; facility cost undisclosed). Sources: SiliconANGLE, Introl, Global Data Center Hub.",
        ),
        (
            "OpenAI — Stargate (Abilene, TX)",
            "~$25\u{2013}30B+ for ~400\u{2013}450k Nvidia GB200 (estimate; chips owned/financed on the Stargate side)",
            "~$15B facility for 1.2 GW — built by Crusoe, financed separately via Blue Owl/JPMorgan, explicitly excludes the chips.",
            "~65\u{2013}70% silicon — the only one of the three with a separately-financed plant figure to check against. Sources: CNBC, DataCenterDynamics, Crusoe.",
        ),
        (
            "Anthropic — mostly rented compute",
            "Largely leased, not owned: AWS Trainium2 (>1M, \"Project Rainier\"), Google TPU v7 (\u{2264}1M), Azure (Nvidia), xAI Colossus 1 (~$1.25B/mo)",
            "$50B Fluidstack build (Abernathy, TX + Lake Mariner, NY); compute-vs-real-estate split not disclosed.",
            "n/a — Anthropic's spend is dominated by multi-year compute leases (opex), not an owned chip-vs-plant capex split. Sources: Anthropic, CNBC, DataCenterDynamics.",
        ),
    ];
    let priv_rows: Vec<Vec<(String, bool, Color, Option<String>)>> = priv_cells
        .iter()
        .map(|(co, gpu, plant, basis)| {
            vec![
                (co.to_string(), true, company_c.clone(), None),
                (gpu.to_string(), false, capex_c.clone(), None),
                (plant.to_string(), false, ink.clone(), None),
                (basis.to_string(), false, note_c.clone(), None),
            ]
        })
        .collect();
    let priv_bottom = pdf.draw_table(s_x, t4 + 6.0, &priv_w, &priv_head, &priv_rows, &pal, cell, head, lh, pad_x, pad_y);

    let pfw = PAGE_W - 2.0 * MARGIN_X;
    let mut pf = priv_bottom + 16.0;
    pf = pdf.paragraph(MARGIN_X, pf, "Industry rule of thumb for an all-in AI training cluster: GPUs/servers \u{2248} 60\u{2013}80% of capex, the physical facility (shell, power, cooling, land) \u{2248} 20\u{2013}40% (Epoch AI; SemiAnalysis). xAI's reported chip-only figure and OpenAI's separately-financed ~$15B for 1.2 GW of plant are both consistent with this.", 7.5, gray.clone(), pfw) + 3.0;
    pf = pdf.paragraph(MARGIN_X, pf, "This contrasts with the public companies' audited PP&E split on page 3: there the \"compute\" and real-estate buckets are reported line items; here both sides are estimates, and for Anthropic the spend is mostly multi-year compute leases (opex) rather than owned capital.", 7.5, gray.clone(), pfw) + 3.0;
    pf = pdf.paragraph(MARGIN_X, pf, "The exception: xAI's compute is sold through SpaceX, public since June 2026. SpaceX's IPO Free Writing Prospectus (Rule 433, File 333-296070, filed 5 Jun 2026) discloses a Cloud Service Agreement with Google \u{2014} $920M/mo for ~110k Nvidia GPUs + CPUs/memory, Oct 2026\u{2013}Jun 2029 (~$11B/yr, ~$30B over the term), ramping at a reduced fee through Sep 2026. Together with the Anthropic lease ($1.25B/mo for Colossus 1), this was the first xAI/SpaceX compute revenue to surface in an SEC filing. SpaceX's Q3-2026 10-Q now books it: SI \"infrastructure\" revenue $7.0B in Q3 (9M: $9.7B), one SI customer = 34.5% of Q3 revenue, SI capex $40.0B in 9M-26, and servers & networking gross PP&E $43.2B (page 3).", 7.5, gray.clone(), pfw) + 3.0;
    pf = pdf.paragraph(MARGIN_X, pf, "A second FWP (8 Jun 2026) attaches SpaceX's BaFin-approved EU retail prospectus, which also quantifies the hardware: Colossus I+II \u{2248}1.0 GW of compute power collectively; Colossus 1's first cluster ~100k H100 (~130 MW) online in 122 days, Colossus 2's first cluster ~110k GB200 (~210 MW) in 91 days, with \u{2265}220k GB300 and >400 MW more in the next phase \u{2014} the first GW capacity figure for xAI in an SEC-filed document. SpaceX's 10-Qs now report it as a KPI: \"nameplate compute\" (installed GPUs \u{00d7} all-in power) of 1.7 GW at 30 Sep 2026, up from 1.4 GW at 30 Jun and 0.6 GW a year earlier (see page 5).", 7.5, gray.clone(), pfw) + 3.0;
    pdf.paragraph(MARGIN_X, pf, "Links to each operator's primary source are in the Capex column on page 1; Amazon's Q3 10-Q also discloses the AWS expansions with OpenAI (+$100B over 8 yrs) and Anthropic (>$100B over 10 yrs).", 7.5, gray.clone(), pfw);

    let page4 = PdfPage::new(printpdf::Mm(297.0), printpdf::Mm(210.0), std::mem::take(&mut pdf.ops));

    // ===================== PAGE 5: off-grid vs on-grid CAPACITY =====================
    let offc = costgw_c.clone(); // amber — off-grid (press, not in SEC)
    let secc = capex_c.clone();  // green — capacity actually disclosed in the filing

    let mut t5 = 24.0f32;
    pdf.line(MARGIN_X, by(t5), "Off-grid vs on-grid capacity — and how little of it is in the SEC filings", true, 15.0, title_c.clone(), None);
    t5 += 15.0;
    t5 = pdf.paragraph(MARGIN_X, t5, "How each operator's data centers are powered, in GW. The off-grid / behind-the-meter column is press / permit / satellite-sourced (Cleanview) — it does NOT appear in any SEC filing. Capacity is an SEC figure ONLY for CoreWeave (10-K / 8-K), Nebius (20-F) and xAI via SpaceX (prospectus, now a 10-Q KPI) — shown in green; every other GW here is a press/analyst estimate, since the hyperscalers disclose no capacity and OpenAI/Anthropic file nothing.", 9.0, gray.clone(), PAGE_W - 2.0 * MARGIN_X) + 2.0;

    let og_head = [
        "Operator",
        "Off-grid / behind-the-meter capacity  (press \u{2014} NOT in SEC filings)",
        "On-grid capacity  (green = disclosed in the SEC filing)",
    ];
    let og_w = [120.0f32, 340.0, 326.0]; // 786
    // (operator, off-grid text, on-grid text, on-grid figure is SEC-disclosed)
    let og: [(&str, &str, &str, bool); 10] = [
        ("xAI \u{2014} Colossus (Memphis, TN)",
         "~1.5 GW of on-site gas generators (~60 turbines, 2 sites) \u{2014} powering the SEC-disclosed compute",
         "\u{2014}  off-grid by design; total compute IS SEC-disclosed: 1.7 GW nameplate compute (SpaceX 10-Q, 30 Sep 2026; ~1.0 GW in the Jun 2026 prospectus) \u{2014} grid split still not stated", true),
        ("OpenAI \u{2014} Stargate (Abilene, TX +)",
         "Abilene: Crusoe-built on-site gas (within 1.2 GW). One planned site = 2.45 GW on-site (blocked by a New Mexico pipeline denial)",
         "\u{2014}  campus self-powered; grid share n/d", false),
        ("Meta",
         "~0.4 GW behind-the-meter gas (Williams 2\u{00d7}200 MW, New Albany OH) + a Tennessee \"tent\" site (n/d). Absent from the 10-K",
         "Several GW older fleet, grid-connected \u{2014} not quantified in SEC", false),
        ("Oracle (OCI)",
         "Operates the Crusoe-built Abilene campus (on-site gas); attribution shared with Crusoe / OpenAI",
         "~2\u{2013}3 GW OCI fleet est., grid \u{2014} total not in SEC; 8-K release: +0.85 GW delivered in Q1 FY27 (Jun\u{2013}Aug 2026)", false),
        ("Amazon (AWS)",
         "None identified \u{2014} grid-connected (20-yr electricity-supply contracts)",
         "~10\u{2013}15+ GW est., grid \u{2014} not quantified in SEC", false),
        ("Microsoft (Azure)",
         "None identified \u{2014} grid-connected",
         "~5\u{2013}8+ GW est., grid \u{2014} not quantified in SEC", false),
        ("Alphabet (Google)",
         "None identified \u{2014} third-party PPAs / renewables, grid",
         "Several GW est., grid \u{2014} not quantified in SEC", false),
        ("CoreWeave (CRWV)",
         "None \u{2014} on-site generation is diesel backup only",
         "~1.7 GW active / >4.6 GW contracted (Q3-26 8-K); FY25 10-K: 0.85 / 3.1 GW", true),
        ("Nebius (NBIS)",
         "None \u{2014} owned / greenfield, grid-connected",
         "0.17 GW active / >2 GW contracted \u{2014} disclosed in the 20-F", true),
        ("Anthropic",
         "None owned \u{2014} rents partner compute (some itself off-grid, e.g. xAI Colossus)",
         "Via partners (AWS / Google / Azure) \u{2014} n/d", false),
    ];
    let og_rows: Vec<Vec<(String, bool, Color, Option<String>)>> = og
        .iter()
        .map(|(op, off, on, is_sec)| {
            vec![
                (op.to_string(), true, company_c.clone(), None),
                (off.to_string(), false, offc.clone(), None),
                (on.to_string(), *is_sec, if *is_sec { secc.clone() } else { ink.clone() }, None),
            ]
        })
        .collect();
    let og_bottom = pdf.draw_table(s_x, t5 + 6.0, &og_w, &og_head, &og_rows, &pal, cell, head, lh, pad_x, pad_y);

    let ofw = PAGE_W - 2.0 * MARGIN_X;
    let mut of = og_bottom + 13.0;
    of = pdf.paragraph(MARGIN_X, of, "The capacity split (press, not SEC): Cleanview counts ~56 GW of planned behind-the-meter / off-grid capacity \u{2014} about 30% of all planned US data-center capacity \u{2014} with ~2 GW online today, almost entirely gas-fired. The other ~70% is grid-connected. None of this off-grid split appears in any SEC filing.", 7.4, offc.clone(), ofw) + 2.5;
    of = pdf.paragraph(MARGIN_X, of, "Per the filings: 0 SEC filers disclose any off-grid / self-generated capacity or an on-/off-grid split. Three quantify capacity at all: CoreWeave (10-K; ~1.7 GW active by Q3 per its 8-K release) and Nebius (20-F) on-grid, and xAI via SpaceX \u{2014} first in the IPO prospectus (FWP, 8 Jun 2026: Colossus I+II \u{2248}1.0 GW), now as a 10-Q KPI: 1.7 GW nameplate compute at 30 Sep 2026. Oracle's 8-K states only an increment (+850 MW in Q1 FY27). The hyperscalers disclose no GW totals; OpenAI and Anthropic file nothing.", 7.4, gray.clone(), ofw) + 2.5;
    of = pdf.paragraph(MARGIN_X, of, "Off-grid figures are press / satellite / permit-sourced: xAI ~1.5 GW of on-site turbines (Memphis); OpenAI Stargate one planned site 2.45 GW on-site (New Mexico pipeline denied); Meta's $1.6B / 400 MW Williams plant (New Albany). On-grid GW for the hyperscalers are analyst estimates, not SEC figures \u{2014} even SpaceX's prospectus states no grid split for Colossus.", 7.4, gray.clone(), ofw);
    pdf.line(MARGIN_X, by(of), "Cleanview \u{2014} \"Bypassing the Grid\" (behind-the-meter data centers, 2026) \u{2197}", false, 7.4, link_c.clone(), Some(CLEANVIEW));
    of += 9.5;
    pdf.line(MARGIN_X, by(of), "SpaceX \u{2014} IPO FWP of 8 Jun 2026 (BaFin-approved EU retail prospectus, incl. the Colossus capacity disclosures) \u{2197}", false, 7.4, link_c.clone(), Some(SPACEX_EU_FWP));
    of += 9.5;
    pdf.line(MARGIN_X, by(of), "SpaceX \u{2014} Form 10-Q for Q3 2026 (\"nameplate compute\" 1.7 GW, SI segment capex) \u{2197}", false, 7.4, link_c.clone(), Some(SPCX_Q));
    of += 9.5;
    pdf.line(MARGIN_X, by(of), "CoreWeave \u{2014} Q3 2026 earnings release (8-K Ex. 99.1: ~1.7 GW active, >4.6 GW contracted power) \u{2197}", false, 7.4, link_c.clone(), Some(CRWV_PR));

    let page5 = PdfPage::new(printpdf::Mm(297.0), printpdf::Mm(210.0), std::mem::take(&mut pdf.ops));

    // ---- Save ----
    doc.with_pages(vec![page1, page2, page3, page4, page5]);
    let mut sw: Vec<printpdf::PdfWarnMsg> = Vec::new();
    let bytes = doc.save(&PdfSaveOptions::default(), &mut sw);
    std::fs::write("pdf/datacenter_sources.pdf", &bytes).expect("write pdf");
    println!("Wrote pdf/datacenter_sources.pdf ({} bytes)", bytes.len());
}
