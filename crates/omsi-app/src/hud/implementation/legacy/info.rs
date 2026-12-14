//! The information drawn over the picture: the frame rate, the information bar, the
//! timetable window and a tutorial page.

use super::super::super::domain::{Frame, InfoItem, InfoTip, InfoTone};
use super::*;
use crate::hud::interface::output::{Renderer, Scene, TextureId};

/// One item of the information bar, laid out: its text, the icon before it, how wide the
/// two are and how tall its box is, and what it says under the mouse.
struct Piece {
    l: Label,
    tone: InfoTone,
    icon: Option<TextureId>,
    /// The icon's side, and with the gap after it (0 without an icon; no gap before nothing).
    icon_side: f32,
    icon_w: f32,
    /// The text's box: the text, or the badge, the sign or the chip round it.
    body_w: f32,
    /// The speed limit's sign: its side, centred in the box (0: a road without a limit, the
    /// box kept empty).
    sign: f32,
    h: f32,
    /// The tooltip, and whether it is a name drawn as it is.
    tip: Option<(String, bool)>,
}

impl Piece {
    fn w(&self) -> f32 {
        self.icon_w + self.body_w
    }
}

/// One readout of an information bar's second tier, laid out.
struct TierCell {
    icon: Option<TextureId>,
    items: Vec<(Label, InfoTone, f32)>,
    pub(super) w: f32,
    pub(super) h: f32,
    meter: Option<f32>,
    alert: bool,
    tip: Option<String>,
}

/// The muted grey of the bar's icons and names.
const INFO_MUTED: [u8; 4] = [163, 168, 178, 255];
/// Late, a tank nearly empty: the red of the bar (and of its chip's text).
const INFO_RED: [u8; 4] = [238, 106, 95, 255];
const INFO_GREEN: [u8; 4] = [95, 207, 138, 255];
/// A lamp of the bar out (its icon dark on the plate) and lit (white).
const LAMP_OUT: [u8; 4] = [72, 76, 84, 255];
const LAMP_LIT: [u8; 4] = [255, 255, 255, 255];
/// The pedal bars, left to right as the pedals stand: the clutch, the brake, the throttle;
/// full colours, so that a bar reads at a glance beside the bar's pale text.
const PEDAL_COLOURS: [[u8; 4]; 3] = [[48, 120, 240, 255], [226, 48, 40, 255], [72, 214, 56, 255]];
/// The groove behind a pedal bar (the part of it not pressed).
const PEDAL_TRACK: [u8; 4] = [58, 59, 63, 255];
/// A pedal bar's width and the gap between two, and their height, at size factor 1.
const PEDAL_BAR_W: f32 = 6.0;
const PEDAL_BAR_GAP: f32 = 3.0;
const PEDAL_BAR_H: f32 = 18.0;

/// The colour of an item's text by its tone.
fn info_colour(tone: InfoTone) -> [u8; 4] {
    match tone {
        InfoTone::Dim => txt(INFO_MUTED),
        InfoTone::Badge => on_accent(),
        InfoTone::Limit => [26, 17, 0, 0],
        InfoTone::Late => txt(INFO_RED),
        InfoTone::Delay(1) => [255, 150, 140, 0],
        InfoTone::Delay(-1) => [139, 230, 173, 0],
        InfoTone::Delay(_) => accent_ink(),
        InfoTone::Plain
        | InfoTone::Fps(_)
        | InfoTone::Speed
        | InfoTone::Pedals(_)
        | InfoTone::Light(_) => [255, 255, 255, 0],
    }
}

/// The information bar's groups in rows no wider than `room` (`widths`: each group's), each
/// as many groups as fit with `gap` between them; a group wider than the room alone is a row
/// of its own (it ran off both sides of a narrow window, and on a phone it lay under the
/// buttons along the top, #1164).
pub fn info_rows(widths: &[f32], gap: f32, room: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0f32;
    for (k, w) in widths.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if used + gap + w <= room => {
                row.push(k);
                used += gap + w;
            }
            _ => {
                rows.push(vec![k]);
                used = *w;
            }
        }
    }
    rows
}

/// The colour of the dot beside a frame rate: green, amber or red (`fps_level`).
pub fn fps_dot(fps: f32) -> [u8; 4] {
    fps_tone(fps_level(fps))
}

/// 0 keeps up (50 and over), 1 slow (30 to 49), 2 struggles.
pub fn fps_level(fps: f32) -> u8 {
    if fps >= 50.0 {
        0
    } else if fps >= 30.0 {
        1
    } else {
        2
    }
}

/// The colour of a frame rate's dot by its level (`fps_level`): green, amber, red.
fn fps_tone(level: u8) -> [u8; 4] {
    match level {
        0 => INFO_GREEN,
        1 => [232, 171, 58, 255],
        _ => INFO_RED,
    }
}

impl Ui {
    /// The frame rate, top right, with a dot of its tone: a small plate like the
    /// information bar's.
    pub(super) fn draw_fps(&mut self, r: &Renderer, scene: &mut Scene, f: &Frame, s: f32) {
        if let Some((fps, low)) = f.fps {
            let text = match low {
                Some(low) => format!("{fps:.0} fps   ·   {} {low:.0}", omsi_ui::tr("1 % low")),
                None => format!("{fps:.0} fps"),
            };
            let l = self
                .text
                .label(r, scene, &text, (13.0 * s) as u32, [255, 255, 255, 0]);
            let dot = 7.0 * s;
            let x = f.width - l.w as f32 - 18.0 * s - dot - 6.0 * s;
            let (y0, y1) = (10.0 * s - 3.0 * s, 10.0 * s + l.h as f32 + 3.0 * s);
            // (on a plate, as the notes are: over a bright sky the outline alone was not enough)
            let panel = [
                22,
                22,
                22,
                (255.0 * self.text.backdrop).round().clamp(0.0, 255.0) as u8,
            ];
            self.text.rounded(
                r,
                scene,
                [x - 9.0 * s, y0, x + l.w as f32 + dot + 15.0 * s, y1],
                omsi_ui::theme::corner(8.0 * s),
                panel,
            );
            let cy = (y0 + y1) * 0.5;
            self.text.rounded(
                r,
                scene,
                [x, cy - dot * 0.5, x + dot, cy + dot * 0.5],
                dot * 0.5,
                fps_dot(fps),
            );
            let tx = x + dot + 6.0 * s;
            let ty = cy - l.h as f32 * 0.5;
            scene
                .overlays
                .push((l.tex, [tx, ty, tx + l.w as f32, ty + l.h as f32]));
        }
    }

    /// How wide `template` is drawn at `size` (a label's box, as the item's own text is
    /// measured, not the advance of its letters): the room an item keeps whatever its value.
    fn kept(
        &mut self,
        r: &Renderer,
        scene: &mut Scene,
        template: &str,
        size: u32,
        colour: [u8; 4],
    ) -> f32 {
        self.text.label_raw(r, scene, template, size, colour).w as f32
    }

    /// One item of the information bar measured (and its text and icon drawn into textures):
    /// `px` the bar's text size, `large` the Essentials layout's speed and sign.
    #[allow(clippy::too_many_arguments)]
    fn info_piece(
        &mut self,
        r: &Renderer,
        scene: &mut Scene,
        it: &InfoItem,
        px: u32,
        large: bool,
        alert: bool,
        s: f32,
    ) -> Piece {
        let colour = info_colour(it.tone);
        let size = match it.tone {
            InfoTone::Speed if large => (28.0 * s) as u32 | BOLD,
            InfoTone::Speed => (px as f32 + 2.0 * s) as u32 | BOLD,
            InfoTone::Badge | InfoTone::Limit | InfoTone::Delay(_) => (px as f32 - s) as u32 | BOLD,
            _ => px,
        };
        // (a long name - the route - is cut short so that the next stop keeps its room; its
        // whole is the tooltip then)
        let mut tip = it.tip.clone().map(|t| (t, false));
        let text = if it.clip {
            // (the whole of a name from the map is drawn as it is, like the name)
            tip = tip.map(|(t, _)| (t, it.raw));
            let cut = clip_to(&self.text, &it.text, px as f32, 260.0 * s);
            if cut == it.text {
                tip = None;
            }
            cut
        } else {
            it.text.clone()
        };
        let l = if it.raw {
            self.text.label_raw(r, scene, &text, size, colour)
        } else {
            self.text.label(r, scene, &text, size, colour)
        };
        let (lw, lh) = (l.w as f32, l.h as f32);

        // (the room the item keeps whatever its value: the bar does not change its width as
        // the figures change)
        // (measured as the text is, drawn: a label's box is not its advance)
        let lw = match &it.wide {
            Some(wide) => lw.max(self.kept(r, scene, wide, size, colour)),
            None => lw,
        };
        let mut sign = 0.0;
        let (body_w, h) = match it.tone {
            InfoTone::Badge => ((lw + 14.0 * s).max(30.0 * s), lh + 4.0 * s),
            InfoTone::Limit => {
                // (round, as the sign is; the room of a two-figure sign is kept on a road
                // without a limit too, so the bar keeps its width as the limit comes and goes)
                let round = |w: f32, h: f32| (w + 8.0 * s).max(h + 6.0 * s);
                let room = if large {
                    32.0 * s
                } else {
                    let two = self.text.label(r, scene, "00", size, colour);
                    round(two.w as f32, two.h as f32)
                };
                if !it.text.is_empty() {
                    sign = if large { room } else { round(lw, lh) };
                }
                let d = room.max(sign);
                (d, d)
            }
            InfoTone::Speed => (lw.max(self.kept(r, scene, "000", size, colour)), lh),
            InfoTone::Delay(_) => (
                lw.max(self.kept(r, scene, "+00:00", size, colour)) + 18.0 * s,
                lh + 4.0 * s,
            ),
            InfoTone::Fps(_) => (lw + 12.0 * s, lh),
            InfoTone::Pedals(_) => (
                (PEDAL_BAR_W * 3.0 + PEDAL_BAR_GAP * 2.0) * s,
                PEDAL_BAR_H * s,
            ),
            InfoTone::Light(_) => (0.0, 0.0),
            _ => (lw, lh),
        };
        let icon_px = (16.0 * s).round();
        let icon = it.icon.and_then(|name| {
            let ink = match it.tone {
                InfoTone::Light(true) => LAMP_LIT,
                InfoTone::Light(false) => LAMP_OUT,
                _ if alert => INFO_RED,
                _ => INFO_MUTED,
            };
            self.text.icon(r, scene, name, icon_px as u32, ink)
        });
        let icon_side = if icon.is_some() { icon_px } else { 0.0 };
        Piece {
            l,
            tone: it.tone,
            icon,
            icon_side,
            icon_w: if body_w > 0.0 {
                icon_side + 6.0 * s
            } else {
                icon_side
            },
            body_w,
            sign,
            h: h.max(if icon.is_some() { icon_px } else { 0.0 }),
            tip,
        }
    }

    /// Draw an item laid out by `info_piece` from `x`, centred on the line `cy`.
    fn draw_piece(&mut self, r: &Renderer, scene: &mut Scene, p: &Piece, x: f32, cy: f32, s: f32) {
        let (lw, lh) = (p.l.w as f32, p.l.h as f32);
        if let Some(icon) = p.icon {
            let side = p.icon_side;
            let y0 = (cy - side * 0.5).round();
            scene
                .overlays
                .push((icon, [x.round(), y0, x.round() + side, y0 + side]));
        }
        let bx = x + p.icon_w;
        let ty = cy - lh * 0.5;
        let mut tx = bx + (p.body_w - lw) * 0.5;
        match p.tone {
            InfoTone::Badge => {
                let hh = p.h * 0.5;
                self.text.rounded(
                    r,
                    scene,
                    [bx, cy - hh, bx + p.body_w, cy + hh],
                    omsi_ui::theme::corner(5.0 * s),
                    accent(),
                );
            }
            InfoTone::Limit => {
                // (a road without a limit: its room, empty)
                if p.sign <= 0.0 {
                    return;
                }
                let d = p.sign;
                let sx = bx + (p.body_w - d) * 0.5;
                let ring = (d * 0.11).max(2.0 * s);
                self.text.rounded(
                    r,
                    scene,
                    [sx, cy - d * 0.5, sx + d, cy + d * 0.5],
                    d * 0.5,
                    [214, 45, 45, 255],
                );
                self.text.rounded(
                    r,
                    scene,
                    [
                        sx + ring,
                        cy - d * 0.5 + ring,
                        sx + d - ring,
                        cy + d * 0.5 - ring,
                    ],
                    d * 0.5 - ring,
                    [244, 244, 244, 255],
                );
            }
            InfoTone::Speed => tx = bx + p.body_w - lw,
            InfoTone::Delay(kind) => {
                let hh = p.h * 0.5;
                let (fill, edge) = match kind {
                    1 => (fade(INFO_RED, 0.18), fade(INFO_RED, 0.45)),
                    -1 => (fade(INFO_GREEN, 0.16), fade(INFO_GREEN, 0.42)),
                    _ => (fade(accent(), 0.20), fade(accent(), 0.45)),
                };
                let rect = [bx, cy - hh, bx + p.body_w, cy + hh];
                // (a hairline of the chip's colour round its tint, as the mockup's chip)
                self.text.rounded(r, scene, rect, hh, edge);
                self.text.rounded(
                    r,
                    scene,
                    [rect[0] + 1.0, rect[1] + 1.0, rect[2] - 1.0, rect[3] - 1.0],
                    hh - 1.0,
                    [24, 25, 28, 255],
                );
                self.text.rounded(
                    r,
                    scene,
                    [rect[0] + 1.0, rect[1] + 1.0, rect[2] - 1.0, rect[3] - 1.0],
                    hh - 1.0,
                    fill,
                );
            }
            InfoTone::Fps(level) => {
                let d = 7.0 * s;
                self.text.rounded(
                    r,
                    scene,
                    [bx, cy - d * 0.5, bx + d, cy + d * 0.5],
                    d * 0.5,
                    fps_tone(level),
                );
                tx = bx + 12.0 * s;
            }
            InfoTone::Pedals(levels) => {
                // (bars only: the item has no text to draw)
                self.draw_pedal_bars(r, scene, levels, bx, cy, s);
                return;
            }
            // (the icon is the lamp: no text to draw)
            InfoTone::Light(_) => return,
            _ => tx = bx,
        }
        scene.overlays.push((p.l.tex, [tx, ty, tx + lw, ty + lh]));
    }

    /// The pedal bars of [`InfoTone::Pedals`] from `x`, centred on the line `cy`: each a groove
    /// with its colour rising from the bottom by `levels` (percent).
    fn draw_pedal_bars(
        &mut self,
        r: &Renderer,
        scene: &mut Scene,
        levels: [u8; 3],
        x: f32,
        cy: f32,
        s: f32,
    ) {
        let (w, h) = (PEDAL_BAR_W * s, PEDAL_BAR_H * s);
        let (top, bottom) = ((cy - h * 0.5).round(), (cy + h * 0.5).round());
        let corner = (1.5 * s).min(w * 0.5);
        for (k, (level, colour)) in levels.iter().zip(PEDAL_COLOURS).enumerate() {
            let x0 = (x + k as f32 * (PEDAL_BAR_W + PEDAL_BAR_GAP) * s).round();
            self.text
                .rounded(r, scene, [x0, top, x0 + w, bottom], corner, PEDAL_TRACK);
            let fill = (bottom - top) * f32::from((*level).min(100)) / 100.0;
            if fill >= 1.0 {
                self.text.rounded(
                    r,
                    scene,
                    [x0, bottom - fill, x0 + w, bottom],
                    corner.min(fill * 0.5),
                    colour,
                );
            }
        }
    }

    /// The information bar, along the top (or the bottom) in the middle: in as many rows as
    /// the room it has needs, on a rounded plate (two in the Split layout).
    pub(super) fn draw_info(&mut self, r: &Renderer, scene: &mut Scene, f: &Frame, s: f32) {
        self.hits.info_rect = None;
        self.hits.info_chevron = None;
        self.hits.info_tips.clear();
        // (nothing to say - every item switched off, a layout that has only the vehicle's items
        // and no vehicle - is no empty plate)
        let Some(info) = f.info.as_ref().filter(|i| !i.groups.is_empty()) else {
            return;
        };
        let px = (15.0 * s) as u32;
        let pad = 12.0 * s;
        let gap = 6.0 * s;
        let group_gap = 24.0 * s;
        let radius = omsi_ui::theme::corner(8.0 * s);
        let [x0, x1, top_y] = f
            .info_room
            .unwrap_or([12.0 * s, f.width - 12.0 * s, 8.0 * s]);
        // (a touch screen's buttons own the corners: the bar stays in the gap between them)
        let bottom = info.bottom && f.info_room.is_none();
        // the plate: the panel's grey as the opacity setting has it
        let panel = [
            22,
            22,
            22,
            (255.0 * self.text.backdrop).round().clamp(0.0, 255.0) as u8,
        ];
        // each item laid out
        let groups: Vec<Vec<Piece>> = info
            .groups
            .iter()
            .map(|g| {
                g.iter()
                    .map(|it| self.info_piece(r, scene, it, px, info.large, false, s))
                    .collect()
            })
            .collect();
        // (a badge stands a little apart from the name after it)
        let after = |p: &Piece| {
            if p.tone == InfoTone::Badge {
                8.0 * s
            } else {
                gap
            }
        };
        let group_w = |g: &Vec<Piece>| {
            g.iter().map(Piece::w).sum::<f32>()
                + g.iter()
                    .take(g.len().saturating_sub(1))
                    .map(after)
                    .sum::<f32>()
        };
        let widths: Vec<f32> = groups.iter().map(group_w).collect();
        // (the arrow of a two-tier layout takes room at the end of the first tier)
        let chev_w = if info.tiered { 30.0 * s } else { 0.0 };
        let rows = info_rows(&widths, group_gap, (x1 - x0 - pad * 2.0 - chev_w).max(1.0));
        let tallest = groups.iter().flatten().map(|p| p.h).fold(0.0f32, f32::max);
        let row_h = tallest + 10.0 * s;
        let row_w = |row: &Vec<usize>| {
            row.iter().map(|k| widths[*k]).sum::<f32>() + group_gap * (row.len() - 1) as f32
        };
        let lw = rows.iter().map(row_w).fold(0.0f32, f32::max);
        let (w1, h1) = (
            lw + chev_w + pad * 2.0,
            row_h * rows.len() as f32 + pad * 0.5,
        );
        // --- the second tier: small readouts (an icon, a name over a value, a meter under it)
        let small = (12.0 * s) as u32;
        let icon_px = (16.0 * s).round();
        let mut cells: Vec<TierCell> = Vec::new();
        for c in &info.tier2 {
            let items: Vec<(Label, InfoTone, f32)> = c
                .items
                .iter()
                .map(|it| {
                    let px_i = if it.tone == InfoTone::Dim {
                        small
                    } else {
                        px | BOLD
                    };
                    let l = if it.raw {
                        self.text
                            .label_raw(r, scene, &it.text, px_i, info_colour(it.tone))
                    } else {
                        self.text
                            .label(r, scene, &it.text, px_i, info_colour(it.tone))
                    };
                    // (as `info_piece`: the room the value keeps whatever its figures)
                    let kept = it.wide.as_ref().map_or(0.0, |wide| {
                        self.kept(r, scene, wide, px_i, info_colour(it.tone))
                    });
                    let w = (l.w as f32).max(kept)
                        + if matches!(it.tone, InfoTone::Fps(_)) {
                            12.0 * s
                        } else {
                            0.0
                        };
                    (l, it.tone, w)
                })
                .collect();
            let icon = c.icon.and_then(|name| {
                let ink = if c.alert { INFO_RED } else { INFO_MUTED };
                self.text.icon(r, scene, name, icon_px as u32, ink)
            });
            let icon_w = if icon.is_some() {
                icon_px + 8.0 * s
            } else {
                0.0
            };
            let meter_w = if c.meter.is_some() { 64.0 * s } else { 0.0 };
            let w = icon_w + items.iter().map(|i| i.2).fold(meter_w, f32::max);
            let h = items.iter().map(|i| i.0.h as f32).sum::<f32>()
                + if c.meter.is_some() { 10.0 * s } else { 0.0 };
            cells.push(TierCell {
                icon,
                items,
                w,
                h: h.max(icon_px),
                meter: c.meter,
                alert: c.alert,
                tip: c.tip.clone(),
            });
        }
        let cell_ws: Vec<f32> = cells.iter().map(|c| c.w).collect();
        let rows2 = info_rows(&cell_ws, group_gap, (x1 - x0 - pad * 2.0).max(1.0));
        let row2_w = |row: &Vec<usize>| {
            row.iter().map(|k| cell_ws[*k]).sum::<f32>() + group_gap * (row.len() - 1) as f32
        };
        let row2_h = cells.iter().map(|c| c.h).fold(0.0f32, f32::max) + 10.0 * s;
        let (w2, h2) = if cells.is_empty() {
            (0.0, 0.0)
        } else {
            (
                rows2.iter().map(row2_w).fold(0.0f32, f32::max) + pad * 2.0,
                row2_h * rows2.len() as f32 + pad * 0.5,
            )
        };
        // (stacked, the two tiers are one plate as wide as the wider; split, two plates of the
        // same width, 6 px apart)
        let gap2 = if info.split && h2 > 0.0 { 6.0 * s } else { 0.0 };
        let w = w1.max(w2);
        let h = h1 + gap2 + h2;
        let x = (x0 + x1 - w) * 0.5;
        let y = if bottom {
            f.height - h - 10.0 * s
        } else {
            top_y
        };
        let first_h = if info.split { h1 } else { h };
        self.text
            .rounded(r, scene, [x, y, x + w, y + first_h], radius, panel);
        let line = self.text.plate(r, scene, 10);
        for (n, row) in rows.iter().enumerate() {
            let ry = y + pad * 0.25 + n as f32 * row_h;
            let cy = ry + row_h * 0.5;
            let mut cx = x + (w - chev_w - row_w(row)) * 0.5;
            for (i, k) in row.iter().enumerate() {
                if i > 0 {
                    let hx = (cx - group_gap * 0.5).round();
                    scene.overlays.push((
                        line,
                        [hx, ry + 6.0 * s, hx + s.max(1.0), ry + row_h - 6.0 * s],
                    ));
                }
                let g = &groups[*k];
                for (j, p) in g.iter().enumerate() {
                    self.draw_piece(r, scene, p, cx, cy, s);
                    if let Some((tip, raw)) = &p.tip {
                        self.hits.info_tips.push(InfoTip {
                            rect: [cx, cy - row_h * 0.5, cx + p.w(), cy + row_h * 0.5],
                            text: tip.clone(),
                            raw: *raw,
                        });
                    }
                    cx += p.w() + if j + 1 < g.len() { after(p) } else { 0.0 };
                }
                cx += group_gap;
            }
        }
        // the arrow: a small button with a "v" (details folded away: click to show) or
        // a "^" (click to hide), from the HUD's icon family
        if info.tiered {
            let cr = [x + w - chev_w - pad * 0.5, y, x + w, y + h1];
            let hot = over_rect(f.cursor, cr);
            let side = 24.0 * s;
            let (bx, by) = (
                x + w - pad - side + 2.0 * s,
                y + pad * 0.25 + (row_h - side) * 0.5,
            );
            self.text.icon_button(
                r,
                scene,
                [bx, by, bx + side, by + side],
                if info.collapsed {
                    "hud-expand"
                } else {
                    "hud-collapse"
                },
                hot,
                false,
                s,
            );
            self.hits.info_chevron = Some(cr);
        }
        // the second tier
        if h2 > 0.0 {
            let y2 = y + h1 + gap2;
            if info.split {
                self.text
                    .rounded(r, scene, [x, y2, x + w, y2 + h2], radius, panel);
            } else {
                // (a hairline between the tiers)
                let hy = y2.round();
                scene
                    .overlays
                    .push((line, [x + pad, hy, x + w - pad, hy + s.max(1.0)]));
            }
            for (n, row) in rows2.iter().enumerate() {
                let ry = y2 + pad * 0.25 + n as f32 * row2_h;
                let mut cx = x + (w - row2_w(row)) * 0.5;
                for (i, k) in row.iter().enumerate() {
                    let c = &cells[*k];
                    if i > 0 {
                        let hx = (cx - group_gap * 0.5).round();
                        scene.overlays.push((
                            line,
                            [hx, ry + 6.0 * s, hx + s.max(1.0), ry + row2_h - 6.0 * s],
                        ));
                    }
                    if c.alert {
                        // (the cell tinted: no blinking)
                        self.text.rounded(
                            r,
                            scene,
                            [
                                cx - 8.0 * s,
                                ry + 2.0 * s,
                                cx + c.w + 8.0 * s,
                                ry + row2_h - 2.0 * s,
                            ],
                            omsi_ui::theme::corner(6.0 * s),
                            fade(INFO_RED, 0.16),
                        );
                    }
                    if let Some(tip) = &c.tip {
                        self.hits.info_tips.push(InfoTip {
                            rect: [cx, ry, cx + c.w, ry + row2_h],
                            text: tip.clone(),
                            raw: false,
                        });
                    }
                    let mut tx0 = cx;
                    if let Some(icon) = c.icon {
                        let iy = (ry + (row2_h - icon_px) * 0.5).round();
                        scene
                            .overlays
                            .push((icon, [cx.round(), iy, cx.round() + icon_px, iy + icon_px]));
                        tx0 = cx + icon_px + 8.0 * s;
                    }
                    // (the name and the value on the same lines in every cell; a meter hangs
                    // under its value, in the row's padding)
                    let text_h = c.items.iter().map(|i| i.0.h as f32).sum::<f32>();
                    let mut ty = ry + (row2_h - text_h) * 0.5;
                    for (l, tone, _) in &c.items {
                        let mut tx = tx0;
                        if let InfoTone::Fps(level) = tone {
                            let d = 7.0 * s;
                            let cy = ty + l.h as f32 * 0.5;
                            self.text.rounded(
                                r,
                                scene,
                                [tx0, cy - d * 0.5, tx0 + d, cy + d * 0.5],
                                d * 0.5,
                                fps_tone(*level),
                            );
                            tx = tx0 + 12.0 * s;
                        }
                        scene
                            .overlays
                            .push((l.tex, [tx, ty, tx + l.w as f32, ty + l.h as f32]));
                        ty += l.h as f32;
                    }
                    if let Some(level) = c.meter {
                        // a 6 px meter in the accent (red when the tank is marked low), with
                        // a tick at 15 %
                        let (mw, mh) = (64.0 * s, 6.0 * s);
                        let my = (ty + 2.0 * s).round();
                        let rr = omsi_ui::theme::corner(mh * 0.5);
                        self.text.rounded(
                            r,
                            scene,
                            [tx0, my, tx0 + mw, my + mh],
                            rr,
                            [255, 255, 255, 46],
                        );
                        let level = level.clamp(0.0, 1.0);
                        if level > 0.0 {
                            self.text.rounded(
                                r,
                                scene,
                                [tx0, my, tx0 + (mw * level).max(mh), my + mh],
                                rr,
                                if c.alert { INFO_RED } else { accent() },
                            );
                        }
                        let tick = (tx0 + mw * 0.15).round();
                        let white = self.text.plate(r, scene, 12);
                        scene.overlays.push((
                            white,
                            [tick, my - 1.0 * s, tick + s.max(1.0), my + mh + 1.0 * s],
                        ));
                    }
                    cx += c.w + group_gap;
                }
            }
        }
        self.hits.info_rect = Some([x, y, x + w, y + h]);
    }

    /// The timetable window, on the right.
    pub(super) fn draw_timetable(
        &mut self,
        r: &Renderer,
        scene: &mut Scene,
        f: &Frame,
        s: f32,
        corner_top: f32,
        tutorial_w: f32,
    ) {
        if let Some((title, rows)) = f.timetable.as_ref() {
            let px = (14.0 * s) as u32;
            let lh = px as f32 * 1.55;
            let w = (340.0 * s).min(f.width * 0.4);
            let shown = rows.len().min(((f.height * 0.7) / lh) as usize).max(1);
            // (from the stop before the next one on)
            let next = rows.iter().position(|r| r.2 == 1).unwrap_or(0);
            let first = next.saturating_sub(1).min(rows.len().saturating_sub(shown));
            let h = lh * (shown as f32 + 1.6);
            // (left of a tutorial page, which has the same corner)
            let beside = if f.tutorial.is_some() {
                tutorial_w + 12.0 * s
            } else {
                0.0
            };
            let x = (f.width - w - 16.0 * s - beside).max(16.0 * s);
            let y = corner_top;
            let plate = self.text.plate(r, scene, 3);
            scene.overlays.push((plate, [x, y, x + w, y + h]));
            let t = self.text.label(
                r,
                scene,
                &clip_to(&self.text, title, px as f32 * 1.1, w - 20.0 * s),
                (px as f32 * 1.1) as u32,
                [255, 255, 255, 0],
            );
            scene.overlays.push((
                t.tex,
                [
                    x + 10.0 * s,
                    y + 6.0 * s,
                    x + 10.0 * s + t.w as f32,
                    y + 6.0 * s + t.h as f32,
                ],
            ));
            // (the names start after the widest time: "12:03-05" of a stop with a wait)
            let time_w = rows
                .iter()
                .map(|r| self.text.width(&r.1, px as f32))
                .fold(0.0f32, f32::max)
                .max(40.0 * s);
            let name_x = x + 10.0 * s + time_w + 12.0 * s;
            for (k, (name, time, state)) in rows.iter().skip(first).take(shown).enumerate() {
                let ry = y + lh * (k as f32 + 1.3);
                if *state == 1 {
                    let hl = self.text.plate(r, scene, 5);
                    scene.overlays.push((
                        hl,
                        [
                            x + 4.0 * s,
                            ry - 2.0 * s,
                            x + w - 4.0 * s,
                            ry + lh - 4.0 * s,
                        ],
                    ));
                }
                let color = match state {
                    0 => [140, 140, 140, 0],
                    1 => accent_ink(),
                    _ => [235, 235, 235, 0],
                };
                let tl = self.text.label(r, scene, time, px, color);
                scene.overlays.push((
                    tl.tex,
                    [
                        x + 10.0 * s,
                        ry,
                        x + 10.0 * s + tl.w as f32,
                        ry + tl.h as f32,
                    ],
                ));
                let nl = self.text.label(
                    r,
                    scene,
                    &clip_to(&self.text, name, px as f32, x + w - name_x - 10.0 * s),
                    px,
                    color,
                );
                scene
                    .overlays
                    .push((nl.tex, [name_x, ry, name_x + nl.w as f32, ry + nl.h as f32]));
            }
        }
    }

    /// A tutorial page, on the right.
    pub(super) fn draw_tutorial(
        &mut self,
        r: &Renderer,
        scene: &mut Scene,
        f: &Frame,
        s: f32,
        corner_top: f32,
        tutorial_w: f32,
    ) {
        if let Some((title, text, image, at, count)) = f.tutorial {
            let w = tutorial_w;
            let x = f.width - w - 16.0 * s;
            let mut y = corner_top;
            let top = y;
            let pad = 14.0 * s;
            let mut items: Vec<(TextureId, [f32; 4])> = Vec::new();
            if let Some(p) = image {
                let entry = self.images.entry(p.to_path_buf()).or_insert_with(|| {
                    omsi_texture::decode_file(p).ok().map(|img| {
                        let (iw, ih) = (img.width, img.height);
                        (r.add_texture(scene, &img, false), iw, ih)
                    })
                });
                if let Some((tex, iw, ih)) = *entry {
                    let dw = w - pad * 2.0;
                    let dh = dw * ih as f32 / iw.max(1) as f32;
                    items.push((tex, [x + pad, y + pad, x + pad + dw, y + pad + dh]));
                    y += dh + pad;
                }
            }
            y += pad * 0.6;
            let tp = (18.0 * s) as u32;
            if !title.is_empty() {
                for line in wrap(&self.text, title, tp as f32, w - pad * 2.0) {
                    let l = self.text.label(r, scene, &line, tp, accent_ink());
                    items.push((l.tex, [x + pad, y, x + pad + l.w as f32, y + l.h as f32]));
                    y += l.h as f32;
                }
                y += 6.0 * s;
            }
            let bp = (14.0 * s) as u32;
            let max_y = f.height - 60.0 * s;
            'text: for para in text.lines() {
                for line in wrap(&self.text, para, bp as f32, w - pad * 2.0) {
                    if y > max_y {
                        break 'text;
                    }
                    let l = self.text.label(r, scene, &line, bp, [235, 235, 235, 0]);
                    items.push((l.tex, [x + pad, y, x + pad + l.w as f32, y + l.h as f32]));
                    y += l.h as f32 * 0.95;
                }
                y += 5.0 * s;
            }
            let tr = |t: &str| omsi_ui::tr(t).into_owned();
            let foot = format!(
                "{} {}/{}   ·   {}   ·   {}   ·   {}",
                tr("Page"),
                at + 1,
                count,
                tr("Enter next"),
                tr("Page Up back"),
                tr("Ctrl+T hide")
            );
            let l = self
                .text
                .label(r, scene, &foot, (12.0 * s) as u32, [150, 150, 150, 0]);
            y += 4.0 * s;
            items.push((l.tex, [x + pad, y, x + pad + l.w as f32, y + l.h as f32]));
            y += l.h as f32 + pad;
            let plate = self.text.plate(r, scene, 3);
            scene.overlays.push((plate, [x, top, x + w, y]));
            scene.overlays.extend(items);
        }
    }
}
