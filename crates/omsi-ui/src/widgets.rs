//! The launcher's widgets: an immediate-mode toolkit on the rest of this crate.
//!
//! Every frame the pages call the widgets with where they go and what they change; the
//! toolkit draws them, answers whether they were clicked, and keeps the little state a
//! widget needs between frames (hover and press animations, scroll positions, the open
//! dropdown, the focused text field) under an id made from the widget's name.
//!
//! Coordinates are logical pixels (points); `Painter::scale` rasterises text and icons for
//! the display. Clipping (a scrolling list) starts a new layer with its own rounded clip.

use crate::paint::Align;
use crate::theme::*;
use crate::{Atlas, Color, Fonts, Layer, Painter, Rect, Vertex, Weight};
use glam::Vec2;
use hashbrown::HashMap;

pub type Id = u64;

/// How many widths of its box a cut text may be too long for it to slide (past that, its
/// whole shows in a tooltip, quicker to read).
const SLIDE_MOST: f32 = 1.5;

/// The room a tab of [`Ui::tab_strip`] keeps on each side of its label.
pub const TAB_PAD: f32 = 10.0;

/// Where the tabs of a [`Ui::tab_strip`] stand along its line, from the width of each one's
/// label (`label_w`, the padding not counted): `(x, width)` from the line's left. Each tab
/// is as wide as its label and its padding. When they all fit in `view_w`, the room left over
/// is shared out among them, and the line fills the view as a segmented control does.
pub fn tab_places(label_w: &[f32], view_w: f32) -> Vec<(f32, f32)> {
    let widths: Vec<f32> = label_w.iter().map(|w| w + 2.0 * TAB_PAD).collect();
    let sum: f32 = widths.iter().sum();
    let extra = if widths.is_empty() {
        0.0
    } else {
        (view_w - sum).max(0.0) / widths.len() as f32
    };
    let mut x = 0.0;
    widths
        .into_iter()
        .map(|w| {
            let at = (x, w + extra);
            x += w + extra;
            at
        })
        .collect()
}

/// How far a line `view_w` wide that is rolled `roll` must be rolled so that the stretch
/// `x..x + w` of it shows (with `margin` to spare where the line goes on), within `0..=max`.
/// A stretch that already shows leaves the roll as it is.
pub fn roll_to_show(roll: f32, x: f32, w: f32, view_w: f32, max: f32, margin: f32) -> f32 {
    let r = if x - margin < roll {
        x - margin
    } else if x + w + margin > roll + view_w {
        x + w + margin - view_w
    } else {
        roll
    };
    r.clamp(0.0, max.max(0.0))
}

/// How far left a cut text `over` points too wide has slid after the mouse rested on it for
/// `t` seconds: still for a moment, then to its end at a reading pace, a rest there, and back
/// twice as fast; again and again while the mouse stays.
pub fn slide_offset(t: f32, over: f32) -> f32 {
    const WAIT: f32 = 0.6;
    const SPEED: f32 = 40.0;
    const REST: f32 = 1.2;
    if over <= 0.0 {
        return 0.0;
    }
    let go = over / SPEED;
    let back = go * 0.5;
    let p = t.max(0.0) % (WAIT + go + REST + back);
    if p < WAIT {
        0.0
    } else if p < WAIT + go {
        (p - WAIT) * SPEED
    } else if p < WAIT + go + REST {
        over
    } else {
        (over - (p - WAIT - go - REST) * SPEED * 2.0).max(0.0)
    }
}

pub fn id_of(s: &str) -> Id {
    // FNV-1a
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The id of item `n` of the list `list` (an [`id_of`]): one id per item, without a name.
pub fn id_nth(list: Id, n: usize) -> Id {
    list ^ (n as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Keys the widgets care about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    SelectAll,
    Copy,
    Paste,
    Cut,
}

/// What happened since the last frame.
#[derive(Default, Clone)]
pub struct Input {
    pub mouse: Vec2,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub right_down: bool,
    pub right_pressed: bool,
    pub wheel: Vec2,
    pub text: String,
    pub keys: Vec<Key>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// A key as it was pressed (for binding keys): winit's code name.
    pub raw_key: Option<winit::keyboard::KeyCode>,
    pub double_click: bool,
    /// The wheel is a finger dragged over the screen: it scrolls, it never turns a slider or
    /// a time field under the finger.
    pub touch: bool,
}

/// Shift, Ctrl, Alt and the logo key as the launcher knows them. The window says when they
/// change (`ModifiersChanged`) - except on Android, whose winit backend never does: Shift or
/// Ctrl held on a phone's keyboard went unseen there, a key bound with Shift was saved as the
/// letter alone and Ctrl+V typed a "v" (#634). Until the window has said it once, the
/// modifier keys' own presses and releases tell what is held.
#[derive(Default, Clone, Copy)]
pub struct Modifiers {
    /// The modifier keys held, a bit each (left and right apart: one let go of while the
    /// other is still down keeps it held).
    keys: u8,
    /// What the window last said, once it has said anything.
    told: Option<winit::keyboard::ModifiersState>,
}

impl Modifiers {
    fn bit(code: winit::keyboard::KeyCode) -> Option<u8> {
        use winit::keyboard::KeyCode as K;
        let k = [
            K::ShiftLeft,
            K::ShiftRight,
            K::ControlLeft,
            K::ControlRight,
            K::AltLeft,
            K::AltRight,
            K::SuperLeft,
            K::SuperRight,
        ];
        k.iter().position(|c| *c == code).map(|i| 1 << i)
    }

    /// A key went down or up; true when it was a modifier key.
    pub fn key(&mut self, code: winit::keyboard::KeyCode, pressed: bool) -> bool {
        let Some(b) = Self::bit(code) else {
            return false;
        };
        if pressed {
            self.keys |= b;
        } else {
            self.keys &= !b;
        }
        true
    }

    /// The window's `ModifiersChanged`.
    pub fn told(&mut self, m: winit::keyboard::ModifiersState) {
        self.told = Some(m);
    }

    /// The keyboard went to another window: what is let go of there is not held here.
    pub fn release_keys(&mut self) {
        self.keys = 0;
    }

    pub fn state(&self) -> winit::keyboard::ModifiersState {
        use winit::keyboard::ModifiersState as M;
        if let Some(m) = self.told {
            return m;
        }
        let mut m = M::empty();
        for (bits, flag) in [
            (0b11, M::SHIFT),
            (0b1100, M::CONTROL),
            (0b11_0000, M::ALT),
            (0b1100_0000, M::SUPER),
        ] {
            if self.keys & bits != 0 {
                m |= flag;
            }
        }
        m
    }

    /// Ctrl, or the logo key (Cmd on a Mac): the one for copy and paste.
    pub fn command(&self) -> bool {
        let m = self.state();
        m.control_key() || m.super_key()
    }

    /// Into the widgets' input.
    pub fn apply(&self, input: &mut Input) {
        let m = self.state();
        input.shift = m.shift_key();
        input.ctrl = self.command();
        input.alt = m.alt_key();
    }
}

/// An open dropdown: its options are drawn last, over everything.
#[derive(Clone)]
struct Popup {
    id: Id,
    anchor: Rect,
    options: Vec<String>,
    selected: usize,
    scroll: f32,
    opened: f32,
    /// Filled when an option was clicked: read by `select` next frame.
    picked: Option<usize>,
    /// The scrollbar is being dragged: where in the thumb it was taken.
    drag: Option<f32>,
    /// Typed while the list is open: only the options with it in their name are shown (a
    /// map's many entry points, #747).
    query: String,
    /// The options are the game's names: drawn as they are, not translated.
    as_is: bool,
}

impl Popup {
    /// The options shown (their places in `options`): those with the typed text in them.
    fn shown(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        (0..self.options.len())
            .filter(|&k| q.is_empty() || matches(&self.options[k], &q))
            .collect()
    }
}

pub fn matches(text: &str, q: &str) -> bool {
    text.to_lowercase().contains(q) || crate::tr(text).to_lowercase().contains(q)
}

/// A calendar dropdown for a date field.
#[derive(Clone)]
struct DatePopup {
    id: Id,
    anchor: Rect,
    year: i32,
    month: u32,
    /// The date the field shows (marked in the calendar).
    current: (i32, u32, u32),
    picked: Option<(i32, u32, u32)>,
    opened: f32,
}

pub struct Ui {
    pub fonts: Fonts,
    pub atlas: Atlas,
    pub input: Input,
    pub scale: f32,
    pub size: Vec2,
    pub time: f32,
    pub dt: f32,
    /// Layers: how they are seen, what is drawn, and with which texture (0: the atlas).
    layers: Vec<(Layer, Painter, usize)>,
    clip_stack: Vec<(Rect, f32)>,
    /// How opaque what is drawn now is (`push_fade`), and the values it had before.
    fade: f32,
    fade_stack: Vec<f32>,
    /// Something is still on its way (`tween`, `appear`): the next frame should come soon.
    moving: bool,
    /// The launcher's tooltips: every button names itself in one, and each shows after the
    /// mouse has rested a whole second (the game's own menus stay as they are).
    pub auto_tips: bool,
    /// No text smaller than this many physical pixels (Fluent's caption, 12, in the
    /// launcher; 0: as asked), whatever the window's scale.
    pub text_floor: f32,
    pub hot: Option<Id>,
    pub active: Option<Id>,
    pub focus: Option<Id>,
    /// Keyboard focus over the clickable widgets (off unless `nav.enabled`).
    pub nav: crate::nav::KeyNav,
    /// The widget that took the mouse wheel this frame (the innermost scroll area).
    wheel_taken: bool,
    anims: HashMap<Id, f32>,
    pub scroll: HashMap<Id, f32>,
    popup: Option<Popup>,
    date_popup: Option<DatePopup>,
    /// Text fields: caret position (chars) and the time it last moved.
    caret: HashMap<Id, (usize, f32)>,
    /// Text fields: selection anchor and caret position (chars).
    selection: HashMap<Id, (usize, usize)>,
    /// Text fields: pending mouse position for placing the caret.
    text_click: HashMap<Id, f32>,
    pub cursor: winit::window::CursorIcon,
    pub clipboard_out: Option<String>,
    pub clipboard_in: Option<String>,
    /// Rects the mouse is over UI in (the rest of the window is the 3D showroom).
    pub over_ui: bool,
    /// The panel of the Alt bar this frame, if it was drawn: a translucent window over it
    /// paints that part opaque, so the tiles do not show through.
    pub opaque_under: Option<Rect>,
    tooltip: Option<(String, Vec2)>,
    /// The tooltip is a name shown as it is (not translated), broken anywhere it must be.
    tooltip_raw: bool,
    /// (tests, here and with the `testing` feature) Where each clickable widget was this
    /// frame, by id.
    #[cfg(any(test, feature = "testing"))]
    pub drawn: HashMap<Id, Rect>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            fonts: Fonts::new(),
            atlas: Atlas::new(2048),
            input: Input::default(),
            scale: 1.0,
            size: Vec2::new(1280.0, 800.0),
            time: 0.0,
            dt: 1.0 / 60.0,
            layers: Vec::new(),
            clip_stack: Vec::new(),
            fade: 1.0,
            fade_stack: Vec::new(),
            moving: false,
            auto_tips: false,
            text_floor: 0.0,
            hot: None,
            active: None,
            focus: None,
            nav: Default::default(),
            wheel_taken: false,
            anims: HashMap::new(),
            scroll: HashMap::new(),
            popup: None,
            date_popup: None,
            caret: HashMap::new(),
            selection: HashMap::new(),
            text_click: HashMap::new(),
            cursor: winit::window::CursorIcon::Default,
            clipboard_out: None,
            clipboard_in: None,
            over_ui: false,
            opaque_under: None,
            tooltip: None,
            tooltip_raw: false,
            #[cfg(any(test, feature = "testing"))]
            drawn: HashMap::new(),
        }
    }

    /// Start a frame: the window's size in points and its scale.
    pub fn begin(&mut self, size: Vec2, scale: f32, dt: f32) {
        self.size = size;
        self.scale = scale;
        self.fonts.floor = if self.text_floor > 0.0 && scale > 0.0 {
            self.text_floor / scale
        } else {
            0.0
        };
        self.dt = dt.clamp(0.0, 0.1);
        self.time += self.dt;
        self.atlas.begin_frame();
        self.layers.clear();
        self.clip_stack.clear();
        self.fade = 1.0;
        self.fade_stack.clear();
        self.moving = false;
        self.hot = None;
        self.wheel_taken = false;
        self.cursor = winit::window::CursorIcon::Default;
        self.over_ui = false;
        self.opaque_under = None;
        self.tooltip = None;
        self.tooltip_raw = false;
        #[cfg(any(test, feature = "testing"))]
        self.drawn.clear();
        self.push_layer(Rect::new(0.0, 0.0, size.x, size.y), 0.0);
        // typing into an open dropdown searches it: the keys are the list's, not the page's
        if let Some(p) = self.popup.as_mut() {
            let before = p.query.clone();
            p.query
                .extend(self.input.text.chars().filter(|c| !c.is_control()));
            self.input.text.clear();
            let mut close = false;
            self.input.keys.retain(|k| match k {
                Key::Backspace => {
                    p.query.pop();
                    false
                }
                Key::Escape => {
                    close = p.query.is_empty();
                    p.query.clear();
                    false
                }
                Key::Enter => {
                    p.picked = p.shown().first().copied();
                    false
                }
                _ => true,
            });
            if p.query != before {
                p.scroll = 0.0;
            }
            if close {
                self.popup = None;
            }
        }
        // a click outside the open dropdown closes it (the click does nothing else)
        if self.input.pressed {
            if let Some(p) = &self.popup {
                if !popup_rect(p, self.size).contains(self.input.mouse)
                    && !p.anchor.contains(self.input.mouse)
                    && p.opened >= 1.0
                {
                    self.popup = None;
                    self.input.pressed = false;
                }
            }
            if let Some(p) = &self.date_popup {
                if !date_rect(p, self.size).contains(self.input.mouse)
                    && !p.anchor.contains(self.input.mouse)
                {
                    self.date_popup = None;
                    self.input.pressed = false;
                }
            }
        }
        let modal = self.popup.is_some() || self.date_popup.is_some();
        self.nav.begin(&mut self.input, &mut self.focus, modal);
    }

    fn push_layer(&mut self, clip: Rect, radius: f32) {
        let s = self.scale;
        let layer = Layer {
            view_proj: glam::Mat4::IDENTITY,
            viewport: [0.0, 0.0, self.size.x, self.size.y],
            clip: [clip.x * s, clip.y * s, clip.right() * s, clip.bottom() * s],
            radius: radius * s,
            opacity: self.fade,
            px_scale: 0.0,
        };
        self.layers.push((layer, Painter::with_scale(s), 0));
    }

    /// Draw what follows `alpha` times as opaque (inside another fade, both), until
    /// `pop_fade`: something fading in or out as a whole.
    pub fn push_fade(&mut self, alpha: f32) {
        self.fade_stack.push(self.fade);
        self.fade *= alpha.clamp(0.0, 1.0);
        let (r, rad) = self.clip_and_radius();
        self.push_layer(r, rad);
    }

    pub fn pop_fade(&mut self) {
        self.fade = self.fade_stack.pop().unwrap_or(1.0);
        let (r, rad) = self.clip_and_radius();
        self.push_layer(r, rad);
    }

    fn clip_and_radius(&self) -> (Rect, f32) {
        self.clip_stack
            .last()
            .copied()
            .unwrap_or((Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0))
    }

    /// Whether a scroll area took this frame's wheel (what is left scrolls the page).
    pub fn wheel_taken(&self) -> bool {
        // (an open dropdown takes it where it lies, at the end of the frame: a finger
        // sliding its list moved the phone's page behind it as well, #774)
        let m = self.input.mouse;
        self.wheel_taken
            || self
                .popup
                .as_ref()
                .is_some_and(|p| popup_rect(p, self.size).contains(m))
            || self
                .date_popup
                .as_ref()
                .is_some_and(|p| date_rect(p, self.size).contains(m))
    }

    /// The painter of the current layer.
    pub fn p(&mut self) -> &mut Painter {
        &mut self.layers.last_mut().unwrap().1
    }

    /// Draw what follows clipped to `r` (rounded by `radius`), until `pop_clip`.
    pub fn push_clip(&mut self, r: Rect, radius: f32) {
        let r = match self.clip_stack.last() {
            Some((c, _)) => intersect(*c, r),
            None => r,
        };
        self.clip_stack.push((r, radius));
        self.push_layer(r, radius);
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
        let (r, rad) = self
            .clip_stack
            .last()
            .copied()
            .unwrap_or((Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0));
        self.push_layer(r, rad);
    }

    fn clip_now(&self) -> Rect {
        self.clip_stack
            .last()
            .map(|c| c.0)
            .unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y))
    }

    pub fn rect_visible(&self, r: Rect) -> bool {
        let visible = intersect(self.clip_now(), r);
        visible.w > 0.0 && visible.h > 0.0
    }

    /// The mouse is over `r` (and not over an open dropdown lying above it, nor outside the
    /// current clip).
    pub fn hover(&self, r: Rect) -> bool {
        let m = self.input.mouse;
        if !r.contains(m) || !self.clip_now().contains(m) {
            return false;
        }
        if let Some(p) = &self.popup {
            if popup_rect(p, self.size).contains(m) {
                return false;
            }
        }
        if let Some(p) = &self.date_popup {
            if date_rect(p, self.size).contains(m) {
                return false;
            }
        }
        true
    }

    /// A picture of texture `tex` (a render target) filling `r`, its corners rounded.
    pub fn image(&mut self, r: Rect, tex: usize, radius: f32) {
        let clip = intersect(self.clip_now(), r);
        self.push_layer(clip, radius);
        self.layers.last_mut().unwrap().2 = tex;
        let sprite = crate::Sprite {
            uv: [0.0, 0.0, 1.0, 1.0],
            w: r.w,
            h: r.h,
            ascent: 0.0,
        };
        self.p().sprite(
            sprite,
            Vec2::new(r.x, r.y),
            Vec2::new(r.w, r.h),
            Color::WHITE,
        );
        let (c, rad) = self
            .clip_stack
            .last()
            .copied()
            .unwrap_or((Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0));
        self.push_layer(c, rad);
    }

    /// The part `uv` (left, top, right, bottom, 0 to 1) of texture `tex` filling `r`, its
    /// corners rounded.
    pub fn image_part(&mut self, r: Rect, tex: usize, uv: [f32; 4], radius: f32) {
        let clip = intersect(self.clip_now(), r);
        self.push_layer(clip, radius);
        self.layers.last_mut().unwrap().2 = tex;
        let sprite = crate::Sprite {
            uv,
            w: r.w,
            h: r.h,
            ascent: 0.0,
        };
        self.p().sprite(
            sprite,
            Vec2::new(r.x, r.y),
            Vec2::new(r.w, r.h),
            Color::WHITE,
        );
        let (c, rad) = self
            .clip_stack
            .last()
            .copied()
            .unwrap_or((Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0));
        self.push_layer(c, rad);
    }

    /// A picture of texture `tex` (`aspect`: its width over its height) covering `r` with its
    /// centre, the overhang cut, drawn with opacity `alpha`.
    pub fn image_cover(&mut self, r: Rect, tex: usize, aspect: f32, alpha: f32) {
        let clip = intersect(self.clip_now(), r);
        self.push_layer(clip, 0.0);
        self.layers.last_mut().unwrap().2 = tex;
        // the part of the picture that is shown: the whole of one side, a middle strip of the other
        let want = r.w / r.h.max(1.0);
        let (u, v) = if aspect > want {
            (want / aspect, 1.0)
        } else {
            (1.0, aspect / want)
        };
        let sprite = crate::Sprite {
            uv: [
                (1.0 - u) * 0.5,
                (1.0 - v) * 0.5,
                (1.0 + u) * 0.5,
                (1.0 + v) * 0.5,
            ],
            w: r.w,
            h: r.h,
            ascent: 0.0,
        };
        self.p().sprite(
            sprite,
            Vec2::new(r.x, r.y),
            Vec2::new(r.w, r.h),
            Color::WHITE.alpha(alpha),
        );
        let (c, rad) = self
            .clip_stack
            .last()
            .copied()
            .unwrap_or((Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0));
        self.push_layer(c, rad);
    }

    /// Mark `r` as interface (the showroom does not orbit under it).
    pub fn solid(&mut self, r: Rect) {
        if r.contains(self.input.mouse) {
            self.over_ui = true;
        }
    }

    /// Where `anim` of widget `id` stands, without moving it (0 before its first frame).
    pub fn anim_now(&self, id: Id) -> f32 {
        self.anims.get(&id).copied().unwrap_or(0.0)
    }

    /// Eased value towards `to` for widget `id` (time constant in seconds).
    pub fn anim(&mut self, id: Id, to: f32, tau: f32) -> f32 {
        let k = 1.0 - (-self.dt / tau.max(1e-3)).exp();
        let v = self.anims.entry(id).or_insert(to);
        *v += (to - *v) * k;
        *v
    }

    /// A value that travels to `to` in `secs` seconds as Windows 11 moves things (fast, then
    /// slowing to a stop), from wherever it was when `to` last changed; the first time, and
    /// with motion off (`theme::motion`), it is `to` at once.
    pub fn tween(&mut self, id: Id, to: f32, secs: f32) -> f32 {
        let (k_from, k_to, k_at) = (
            id ^ 0x7e3e_0000_0000_0001,
            id ^ 0x7e3e_0000_0000_0002,
            id ^ 0x7e3e_0000_0000_0003,
        );
        let now = self.time;
        let value = |a: &HashMap<Id, f32>| -> Option<(f32, bool)> {
            let (from, target, at) = (*a.get(&k_from)?, *a.get(&k_to)?, *a.get(&k_at)?);
            let p = if secs > 0.0 && crate::theme::motion() {
                (now - at) / secs
            } else {
                1.0
            };
            Some((from + (target - from) * crate::theme::ease_out(p), p < 1.0))
        };
        let value = |ui: &mut Ui| -> Option<f32> {
            let (v, on_way) = value(&ui.anims)?;
            ui.moving |= on_way;
            Some(v)
        };
        match self.anims.get(&k_to).copied() {
            Some(target) if target == to => value(self).unwrap_or(to),
            Some(_) => {
                let from = value(self).unwrap_or(to);
                self.anims.insert(k_from, from);
                self.anims.insert(k_to, to);
                self.anims.insert(k_at, now);
                value(self).unwrap_or(to)
            }
            None => {
                self.anims.insert(k_from, to);
                self.anims.insert(k_to, to);
                self.anims.insert(k_at, now - secs);
                to
            }
        }
    }

    /// How far `id` has come into view, 0 to 1 over `secs` seconds (eased as `tween`) since
    /// it was first drawn - again after a frame it was not drawn in (a window opened again).
    /// 1 with motion off.
    pub fn appear(&mut self, id: Id, secs: f32) -> f32 {
        if !crate::theme::motion() || secs <= 0.0 {
            return 1.0;
        }
        let shown = self.hovered_for(id ^ 0xa99e_a400_0000_0001, true);
        self.moving |= shown < secs;
        crate::theme::ease_out(shown / secs)
    }

    /// Whether something is still on its way to where it ends (`tween`, `appear`): a window
    /// that draws less often while idle should keep drawing at its full rate.
    pub fn moving(&self) -> bool {
        self.moving
    }

    /// For how many seconds `id` has been under the mouse without a break: 0 while it is not,
    /// and counted again from 0 after a frame it was not drawn (a closed bar opened again).
    pub fn hovered_for(&mut self, id: Id, hovered: bool) -> f32 {
        let (start, seen) = (id ^ 0x5eed_7135_0000_0001, id ^ 0x5eed_7135_0000_0002);
        let now = self.time;
        let fresh = self
            .anims
            .get(&seen)
            .is_none_or(|&t| now - t > self.dt * 1.5 + 1e-3);
        if !hovered {
            self.anims.remove(&start);
            self.anims.remove(&seen);
            return 0.0;
        }
        if fresh {
            self.anims.insert(start, now);
        }
        self.anims.insert(seen, now);
        now - self.anims[&start]
    }

    /// Hover/press behaviour of a clickable area: (hovered, pressed now, clicked).
    pub fn interact(&mut self, id: Id, r: Rect) -> (bool, bool, bool) {
        #[cfg(any(test, feature = "testing"))]
        self.drawn.insert(id, r);
        let h = self.hover(r);
        if h {
            self.hot = Some(id);
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        if h && self.input.pressed {
            self.active = Some(id);
        }
        let held = self.active == Some(id) && self.input.down;
        let clicked = self.active == Some(id) && self.input.released && h;
        if self.active == Some(id) && self.input.released {
            self.active = None;
        }
        (h, held, clicked)
    }

    /// While the mouse holds the area `r` (pressed inside it), how far it moved since the last
    /// frame (nothing on the frame it was pressed); None while it does not hold it.
    pub fn drag(&mut self, id: Id, r: Rect) -> Option<Vec2> {
        let (_, held, _) = self.interact(id, r);
        let (kx, ky) = (id ^ 0xd2a6_0000_0000_0001, id ^ 0xd2a6_0000_0000_0002);
        if !held {
            self.anims.remove(&kx);
            self.anims.remove(&ky);
            return None;
        }
        let m = self.input.mouse;
        let last = self.anims.get(&kx).zip(self.anims.get(&ky));
        let d = last.map_or(Vec2::ZERO, |(&x, &y)| m - Vec2::new(x, y));
        self.anims.insert(kx, m.x);
        self.anims.insert(ky, m.y);
        Some(d)
    }

    /// `interact` for a widget that does something when clicked: with the keyboard focus on
    /// (`nav.enabled`) it is also a stop for Tab, and Enter or Space press it. Sliders, text
    /// fields, scroll bars and the cells inside a field use plain `interact`: nothing would
    /// happen on Enter there.
    pub fn interact_key(&mut self, id: Id, r: Rect) -> (bool, bool, bool) {
        let (h, held, mut clicked) = self.interact(id, r);
        if self.nav.enabled {
            let seen = intersect(self.clip_now(), r);
            clicked |= self.nav.seen(id, r, seen);
        }
        (h, held, clicked)
    }

    /// A tooltip for `r`, once the mouse has rested on it a whole second (the game's and the
    /// launcher's alike).
    pub fn tooltip(&mut self, r: Rect, text: &str) {
        let id = id_of(&format!("tip{}{}", r.x, r.y)) ^ 0x55;
        let rest = self.hover(r) && !self.input.down;
        if self.hovered_for(id, rest) >= 1.0 {
            self.tooltip = Some((text.to_string(), self.input.mouse));
            self.tooltip_raw = false;
        }
    }

    // --- text -------------------------------------------------------------------------

    /// Text on its baseline; returns its width.
    pub fn text(
        &mut self,
        text: &str,
        at: Vec2,
        px: f32,
        weight: Weight,
        c: Color,
        align: Align,
    ) -> f32 {
        let Ui {
            atlas,
            fonts,
            layers,
            ..
        } = self;
        layers
            .last_mut()
            .unwrap()
            .1
            .text(atlas, fonts, text, px, weight, at, align, c)
    }

    /// [`Ui::text`] of a text that is not the interface's own (a map's or a bus's name, an
    /// author's description): drawn as it is, not looked up in the translations.
    pub fn text_as_is(
        &mut self,
        text: &str,
        at: Vec2,
        px: f32,
        weight: Weight,
        c: Color,
        align: Align,
    ) -> f32 {
        let Ui {
            atlas,
            fonts,
            layers,
            ..
        } = self;
        layers
            .last_mut()
            .unwrap()
            .1
            .text_as_is(atlas, fonts, text, px, weight, at, align, c)
    }

    /// Text vertically centred in `r`, cut to fit.
    pub fn text_in(
        &mut self,
        text: &str,
        r: Rect,
        px: f32,
        weight: Weight,
        c: Color,
        align: Align,
    ) -> f32 {
        let Ui {
            atlas,
            fonts,
            layers,
            ..
        } = self;
        layers
            .last_mut()
            .unwrap()
            .1
            .text_in(atlas, fonts, text, px, weight, r, align, c)
    }

    /// [`Ui::text_in`], and when the text does not fit `r` (it is cut), resting the mouse on
    /// `r` shows the whole of it in a tooltip. Use it for any name or text that may be longer
    /// than its box.
    pub fn text_in_tip(
        &mut self,
        text: &str,
        r: Rect,
        px: f32,
        weight: Weight,
        c: Color,
        align: Align,
    ) -> f32 {
        let cut = self.fonts.width_as_is(&crate::tr(text), px, weight) > r.w + 0.5;
        if cut {
            // (an interface label slides as it is cut in its box: translated)
            let whole = crate::tr(text).into_owned();
            if self.slide_cut(&whole, r, px, weight, c) {
                return r.w;
            }
            self.tooltip_whole(r, &whole);
        }
        self.text_in(text, r, px, weight, c, align)
    }

    /// A cut text under the mouse slides to show the rest of it, as Windows 11's media and
    /// file names do: it waits a moment, moves left to its end, rests there and comes back.
    /// Drawn whole, clipped to `r`; false (nothing drawn) when the mouse is not on it, motion
    /// is off, or the text is so much longer than its box that sliding would take too long to
    /// read (more than `SLIDE_MOST` boxes): the caller cuts it with an ellipsis and a tooltip.
    fn slide_cut(&mut self, whole: &str, r: Rect, px: f32, weight: Weight, c: Color) -> bool {
        let over = (self.fonts.width_as_is(whole, px, weight) - r.w).max(0.0);
        let on = crate::theme::motion() && over <= r.w * SLIDE_MOST && self.hover(r);
        let id = id_of(&format!("slide:{whole}:{}:{}", r.x as i32, r.y as i32));
        let t = self.hovered_for(id, on);
        if !on {
            return false;
        }
        let dx = slide_offset(t, over);
        let base = r.center().y + self.fonts.cap_height(px, weight) * 0.5;
        self.push_clip(r, 0.0);
        self.text_as_is(whole, Vec2::new(r.x - dx, base), px, weight, c, Align::Left);
        self.pop_clip();
        self.moving = true;
        true
    }

    /// A text that is not the interface's own, as it is, left in `r` and vertically centred,
    /// cut with an ellipsis to fit; resting the mouse on a cut one shows the whole of it.
    pub fn text_in_as_is(&mut self, text: &str, r: Rect, px: f32, weight: Weight, c: Color) {
        let shown = self.cut_as_is(text, r.w, px, weight);
        if shown != text {
            if self.slide_cut(text, r, px, weight, c) {
                return;
            }
            self.tooltip_whole(r, text);
        }
        let base = r.center().y + self.fonts.cap_height(px, weight) * 0.5;
        self.text_as_is(&shown, Vec2::new(r.x, base), px, weight, c, Align::Left);
    }

    /// `text` as it is when it fits `width`; otherwise as much of it as fits with an ellipsis.
    fn cut_as_is(&self, text: &str, width: f32, px: f32, weight: Weight) -> String {
        if self.fonts.width_as_is(text, px, weight) <= width {
            return text.to_string();
        }
        // The longest start of the text that fits with the ellipsis, found by halving: a
        // list of thousands of long lines measures about a dozen times a line, not once a
        // character.
        let chars: Vec<char> = text.chars().collect();
        let with_ellipsis =
            |n: usize| chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        let (mut lo, mut hi) = (0usize, chars.len());
        let mut best: Option<String> = None;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let t = with_ellipsis(mid - 1);
            if self.fonts.width_as_is(&t, px, weight) <= width {
                best = Some(t);
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        best.unwrap_or_default()
    }

    /// The lines [`Ui::text_lines_as_is`] would draw: `text` as it is, broken at spaces (and
    /// inside a word wider than a line) to `width`, at most `max` of them, the last one cut
    /// with an ellipsis when the text goes on past it. True with them when it was cut.
    pub fn lines_as_is(
        &self,
        text: &str,
        width: f32,
        px: f32,
        weight: Weight,
        max: usize,
    ) -> (Vec<String>, bool) {
        let max = max.max(1);
        let mut lines = self.wrap_as_is(text.trim(), width, px, weight);
        if lines.len() <= max {
            return (lines, false);
        }
        let rest = lines[max - 1..].join(" ");
        lines.truncate(max - 1);
        // (the rest was too wide for the line, or the wrap would have kept it on one)
        lines.push(self.cut_as_is(&rest, width, px, weight));
        (lines, true)
    }

    /// A name that is not the interface's own (a vehicle's, a map's), as it is, on up to `max`
    /// lines `lh` apart from `x`, the first one vertically centred on `cy`, so a long name is
    /// read whole instead of cut on one line. When even `max` lines are not enough the last one
    /// ends in an ellipsis and resting the mouse on the text shows the whole of it. Returns how
    /// many lines were drawn.
    #[allow(clippy::too_many_arguments)]
    pub fn text_lines_as_is(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        width: f32,
        px: f32,
        weight: Weight,
        c: Color,
        max: usize,
        lh: f32,
    ) -> usize {
        let (lines, cut) = self.lines_as_is(text, width, px, weight, max);
        let cap = self.fonts.cap_height(px, weight) * 0.5;
        for (n, line) in lines.iter().enumerate() {
            let base = cy + n as f32 * lh + cap;
            self.text_as_is(line, Vec2::new(x, base), px, weight, c, Align::Left);
        }
        if cut {
            let r = Rect::new(x, cy - lh * 0.5, width, lh * lines.len() as f32);
            self.tooltip_whole(r, text.trim());
        }
        lines.len()
    }

    /// A tooltip with the whole of `text` (a cut name's), after the mouse rests on `r`: not
    /// translated (it is a name), and as wide as the screen has room for.
    pub fn tooltip_whole(&mut self, r: Rect, text: &str) {
        self.tooltip(r, text);
        if self.tooltip.as_ref().is_some_and(|t| t.0 == text) {
            self.tooltip_raw = true;
        }
    }

    /// `text` as lines no wider than `width`, as it is: broken at spaces, and inside a word
    /// that is wider than a line by itself (a path, a file name).
    fn wrap_as_is(&self, text: &str, width: f32, px: f32, weight: Weight) -> Vec<String> {
        let fits = |t: &str| self.fonts.width_as_is(t, px, weight) <= width;
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let joined = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if fits(&joined) {
                    line = joined;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                // (a word too wide for a line of its own goes on by characters)
                for ch in word.chars() {
                    let mut next = line.clone();
                    next.push(ch);
                    if !fits(&next) && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        line.push(ch);
                    } else {
                        line = next;
                    }
                }
            }
            lines.push(line);
        }
        lines
    }

    /// Text on its baseline with `tracking` pixels more between its letters (the small
    /// letter-spaced capitals of headings and labels); returns its width. Drawn as it is (the
    /// caller translates the text before it makes it capitals), letter by letter, each where
    /// the whole text would put it plus the spacing, so the font's kerning is kept.
    #[allow(clippy::too_many_arguments)]
    pub fn text_spaced(
        &mut self,
        text: &str,
        at: Vec2,
        px: f32,
        weight: Weight,
        c: Color,
        align: Align,
        tracking: f32,
    ) -> f32 {
        let n = text.chars().count();
        let w = self.fonts.width_as_is(text, px, weight) + tracking * n.saturating_sub(1) as f32;
        let x0 = match align {
            Align::Left => at.x,
            Align::Center => at.x - w * 0.5,
            Align::Right => at.x - w,
        };
        let Ui {
            atlas,
            fonts,
            layers,
            ..
        } = self;
        let p = &mut layers.last_mut().unwrap().1;
        for (k, (i, ch)) in text.char_indices().enumerate() {
            if ch.is_whitespace() {
                continue;
            }
            let x = x0 + fonts.width_as_is(&text[..i], px, weight) + tracking * k as f32;
            let s = &text[i..i + ch.len_utf8()];
            p.text_as_is(
                atlas,
                fonts,
                s,
                px,
                weight,
                Vec2::new(x, at.y),
                Align::Left,
                c,
            );
        }
        w
    }

    /// Several lines broken at spaces to `width`; returns the height used.
    pub fn paragraph(
        &mut self,
        text: &str,
        at: Vec2,
        width: f32,
        px: f32,
        weight: Weight,
        c: Color,
    ) -> f32 {
        let text = &*crate::tr(text);
        let lh = self.fonts.size(px) * 1.38;
        let mut y = at.y + self.fonts.size(px);
        let mut n = 0;
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let t = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if self.fonts.width(&t, px, weight) > width && !line.is_empty() {
                    self.text(&line, Vec2::new(at.x, y), px, weight, c, Align::Left);
                    y += lh;
                    n += 1;
                    line = word.to_string();
                } else {
                    line = t;
                }
            }
            self.text(&line, Vec2::new(at.x, y), px, weight, c, Align::Left);
            y += lh;
            n += 1;
        }
        n as f32 * lh
    }

    /// [`Ui::paragraph`] of a text that is not the interface's own (an author's description):
    /// drawn as it is, broken at spaces (and inside a word wider than a line). Returns the
    /// height used.
    pub fn paragraph_as_is(
        &mut self,
        text: &str,
        at: Vec2,
        width: f32,
        px: f32,
        weight: Weight,
        c: Color,
    ) -> f32 {
        let lh = self.fonts.size(px) * 1.38;
        let lines = self.wrap_as_is(text, width, px, weight);
        for (n, line) in lines.iter().enumerate() {
            let y = at.y + self.fonts.size(px) + n as f32 * lh;
            self.text_as_is(line, Vec2::new(at.x, y), px, weight, c, Align::Left);
        }
        lines.len() as f32 * lh
    }

    /// Height `paragraph_as_is` would take (text already translated; long words break).
    pub fn paragraph_height_as_is(&self, text: &str, width: f32, px: f32, weight: Weight) -> f32 {
        let lh = self.fonts.size(px) * 1.38;
        self.wrap_as_is(text, width, px, weight).len() as f32 * lh
    }

    /// Height `paragraph` would take.
    pub fn paragraph_height(&self, text: &str, width: f32, px: f32, weight: Weight) -> f32 {
        let text = &*crate::tr(text);
        let lh = self.fonts.size(px) * 1.38;
        let mut n = 0;
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let t = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if self.fonts.width(&t, px, weight) > width && !line.is_empty() {
                    n += 1;
                    line = word.to_string();
                } else {
                    line = t;
                }
            }
            n += 1;
        }
        n as f32 * lh
    }

    pub fn icon(&mut self, name: &str, center: Vec2, size: f32, c: Color) {
        let Ui { atlas, layers, .. } = self;
        layers
            .last_mut()
            .unwrap()
            .1
            .icon(atlas, name, center, size, c)
    }

    pub fn width(&self, text: &str, px: f32, weight: Weight) -> f32 {
        self.fonts.width(text, px, weight)
    }

    // --- surfaces ------------------------------------------------------------------------

    /// A panel: flat, dark, a hairline edge.
    pub fn panel(&mut self, r: Rect) {
        self.solid(r);
        let p = self.p();
        p.rounded(r, RADIUS, crate::theme::surface(PANEL));
        p.rounded_border(r, RADIUS, 1.0, EDGE);
    }

    /// A section heading inside a panel: the title as it is written, as Windows 11's cards
    /// name themselves.
    pub fn heading(&mut self, r: Rect, title: &str, icon: Option<&str>) -> Rect {
        let _ = icon;
        self.text(
            title,
            Vec2::new(r.x, r.y + 14.0),
            14.0,
            Weight::Bold,
            TEXT_SOFT,
            Align::Left,
        );
        Rect::new(r.x, r.y + 26.0, r.w, (r.h - 26.0).max(0.0))
    }

    pub fn label(&mut self, r: Rect, text: &str) {
        self.text_in(text, r, 13.0, Weight::Medium, TEXT_DIM, Align::Left);
    }

    // --- controls ------------------------------------------------------------------------

    /// A button. `primary` is the accent-coloured one.
    pub fn button(
        &mut self,
        name: &str,
        r: Rect,
        label: &str,
        icon: Option<&str>,
        kind: ButtonKind,
    ) -> bool {
        let id = id_of(name);
        let (h, held, clicked) = self.interact_key(id, r);
        let t = self.anim(id, if h { 1.0 } else { 0.0 }, 0.06);
        // (pressed, as Windows 11 shows it: the fill steps back from hover and the label
        // dims a little, quickly)
        let p = self.tween(id ^ 0x9e55, if held { 1.0 } else { 0.0 }, MOTION_FAST);
        let rr = if held { r.inset(0.5) } else { r };
        let hover = t * (1.0 - 0.6 * p);
        let (fill, text_c, edge) = match kind {
            ButtonKind::Primary => (
                accent().lighten(0.08 * hover).darken(0.1 * p),
                on_accent().alpha(1.0 - 0.2 * p),
                Color::CLEAR,
            ),
            // (a destructive action is a quiet button that says it in red: the red edge
            // comes with the mouse, so a rare action does not outweigh the page at rest)
            ButtonKind::Danger => (
                FIELD.mix(HOVER, hover),
                DANGER,
                EDGE.mix(DANGER.alpha(0.7), t),
            ),
            ButtonKind::Normal => (FIELD.mix(HOVER, hover), TEXT.mix(TEXT_SOFT, p), EDGE),
            ButtonKind::Ghost => (
                Color::WHITE.alpha(0.05 * hover),
                if h { TEXT } else { TEXT_DIM },
                Color::CLEAR,
            ),
        };
        let rad = CONTROL_RADIUS;
        self.p().rounded(rr, rad, fill);
        if edge.0[3] > 0.0 {
            self.p().rounded_border(rr, rad, 1.0, edge);
        }
        let px = if rr.h >= 44.0 { 14.5 } else { 13.0 };
        let weight = if kind == ButtonKind::Primary {
            Weight::Bold
        } else {
            Weight::Medium
        };
        let tw = self.width(label, px, weight);
        // (the gap after the icon only when a label follows it)
        let iw = if icon.is_some() {
            px * 1.3 + if label.is_empty() { 0.0 } else { 6.0 }
        } else {
            0.0
        };
        let x0 = rr.center().x - (tw + iw) * 0.5;
        if let Some(i) = icon {
            self.icon(
                i,
                Vec2::new(x0 + px * 0.65, rr.center().y),
                px * 1.3,
                text_c,
            );
        }
        self.text_in(
            label,
            Rect::new(x0 + iw, rr.y, tw + 2.0, rr.h),
            px,
            weight,
            text_c,
            Align::Left,
        );
        // (the label in a tooltip only when the button is too narrow to show it whole: a
        // tooltip that repeats what the button already says is noise; a tooltip the caller
        // gives after this one replaces it)
        if self.auto_tips && !label.is_empty() && tw + iw > rr.w - 8.0 {
            self.tooltip(r, label);
        }
        clicked
    }

    /// A round button with only an icon.
    pub fn icon_button(&mut self, name: &str, c: Vec2, r: f32, icon: &str, tip: &str) -> bool {
        let id = id_of(name);
        let rect = Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r);
        let (h, _, clicked) = self.interact_key(id, rect);
        let t = self.anim(id, if h { 1.0 } else { 0.0 }, 0.08);
        self.p().circle(c, r, Color::WHITE.alpha(0.06 * t));
        self.icon(icon, c, r * 1.1, if h { TEXT } else { TEXT_DIM });
        if !tip.is_empty() {
            self.tooltip(rect, tip);
        }
        clicked
    }

    /// A switch: returns true when it was flipped.
    pub fn toggle(&mut self, name: &str, r: Rect, value: &mut bool, label: &str) -> bool {
        let id = id_of(name);
        let (h, _, clicked) = self.interact_key(id, r);
        if clicked {
            *value = !*value;
        }
        let on = self.anim(id, if *value { 1.0 } else { 0.0 }, 0.07);
        // (a Windows 11 switch: an outlined track with a grey knob when off, the accent with
        // a knob in the text colour on it when on)
        let tw = 40.0;
        let th = 20.0;
        let track = Rect::new(r.right() - tw, r.y + (r.h - th) * 0.5, tw, th);
        self.p().rounded(track, th * 0.5, accent().alpha(on));
        if on < 1.0 {
            self.p()
                .rounded_border(track, th * 0.5, 1.0, TRACK_LINE.alpha(1.0 - on));
        }
        let kx = track.x + th * 0.5 + (tw - th) * on;
        let knob = Rect::new(kx - 5.0, track.center().y - 5.0, 10.0, 10.0);
        let grow = if h { 1.0 } else { 0.0 };
        self.p()
            .rounded(knob.inset(-grow), 5.0 + grow, KNOB_OFF.mix(on_accent(), on));
        self.text_in(
            label,
            Rect::new(r.x, r.y, r.w - tw - 10.0, r.h),
            13.0,
            Weight::Regular,
            if h { TEXT } else { TEXT_SOFT },
            Align::Left,
        );
        clicked
    }

    /// A slider over `[min, max]` rounded to `step`; `fmt` makes the value's text.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(
        &mut self,
        name: &str,
        r: Rect,
        value: &mut f32,
        min: f32,
        max: f32,
        step: f32,
        label: &str,
        fmt: &dyn Fn(f32) -> String,
    ) -> bool {
        let id = id_of(name);
        let label_w = if label.is_empty() {
            0.0
        } else {
            (r.w * 0.38).min(170.0)
        };
        let val_w = 58.0;
        let track_r = Rect::new(r.x + label_w, r.y, r.w - label_w - val_w, r.h);
        let (h, held, _) = self.interact(id, track_r.pad(-8.0, 0.0));
        let before = *value;
        if held {
            let t = ((self.input.mouse.x - track_r.x) / track_r.w.max(1.0)).clamp(0.0, 1.0);
            let mut v = min + t * (max - min);
            if step > 0.0 {
                v = (v / step).round() * step;
            }
            *value = v.clamp(min, max);
            self.cursor = winit::window::CursorIcon::Grabbing;
        } else if h && self.input.wheel.y.abs() > 0.0 && !self.wheel_taken && !self.input.touch {
            let k = if step > 0.0 { step } else { (max - min) / 50.0 };
            *value = (*value + self.input.wheel.y.signum() * k).clamp(min, max);
            self.wheel_taken = true;
        }
        let frac = ((*value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
        let shown = self.anim(id ^ 3, frac, 0.06);
        if !label.is_empty() {
            self.text_in(
                label,
                Rect::new(r.x, r.y, label_w - 8.0, r.h),
                13.0,
                Weight::Regular,
                TEXT_SOFT,
                Align::Left,
            );
        }
        let cy = track_r.center().y;
        let th = 4.0;
        let track = Rect::new(track_r.x, cy - th * 0.5, track_r.w, th);
        self.p().rounded(track, th * 0.5, TRACK_LINE);
        self.p().rounded(
            Rect::new(track.x, track.y, track.w * shown, th),
            th * 0.5,
            accent(),
        );
        // (a Windows 11 thumb: a light ring round an accent dot that grows under the mouse)
        let kc = Vec2::new(track.x + track.w * shown, cy);
        self.p().circle(kc, 9.0, Color::hex(0x45474c));
        self.p().circle(kc, 8.0, TEXT);
        self.p().circle(
            kc,
            if held {
                4.0
            } else if h {
                5.5
            } else {
                4.5
            },
            accent(),
        );
        let txt = fmt(*value);
        self.text_in(
            &txt,
            Rect::new(r.right() - val_w + 8.0, r.y, val_w - 8.0, r.h),
            12.5,
            Weight::Medium,
            TEXT,
            Align::Right,
        );
        *value != before
    }

    /// Buttons side by side, one of them chosen.
    pub fn segmented(
        &mut self,
        name: &str,
        r: Rect,
        selected: &mut usize,
        labels: &[&str],
    ) -> bool {
        let n = labels.len().max(1);
        let id = id_of(name);
        self.p().rounded(r, 6.0, FIELD);
        self.p().rounded_border(r, 6.0, 1.0, EDGE);
        let w = r.w / n as f32;
        let at = self.anim(id, *selected as f32, 0.07);
        // (the chosen one lifted a layer, an accent line along its foot)
        let knob = Rect::new(r.x + 3.0 + w * at, r.y + 3.0, w - 6.0, r.h - 6.0);
        self.p().rounded(knob, CONTROL_RADIUS, SELECTED);
        self.p().rounded(
            Rect::new(knob.x + 1.0, knob.bottom() - 2.0, knob.w - 2.0, 2.0),
            1.0,
            accent(),
        );
        let mut changed = false;
        for (k, l) in labels.iter().enumerate() {
            let cell = Rect::new(r.x + w * k as f32, r.y, w, r.h);
            let (h, _, clicked) = self.interact(id ^ (k as u64 + 11), cell);
            if clicked && *selected != k {
                *selected = k;
                changed = true;
            }
            let c = if *selected == k {
                TEXT
            } else if h {
                TEXT_SOFT
            } else {
                TEXT_DIM
            };
            self.text_in(
                l,
                cell.pad(4.0, 0.0),
                12.5,
                Weight::Medium,
                c,
                Align::Center,
            );
        }
        changed
    }

    /// A row of tabs on one line that rolls sideways when they do not all fit in `r`: each
    /// tab keeps its whole label (translated, as [`Ui::segmented`] does), the wheel over the
    /// line rolls it (either way the wheel turns), the chosen tab is rolled into view when it
    /// changes, and a soft edge shows on a side where more tabs lie. When they all fit it
    /// looks like [`Ui::segmented`]. Returns whether a click chose another tab.
    pub fn tab_strip(
        &mut self,
        name: &str,
        r: Rect,
        selected: &mut usize,
        labels: &[&str],
    ) -> bool {
        const PX: f32 = 12.5;
        let id = id_of(name);
        self.p().rounded(r, 6.0, FIELD);
        self.p().rounded_border(r, 6.0, 1.0, EDGE);
        let view = Rect::new(r.x + 3.0, r.y, (r.w - 6.0).max(0.0), r.h);
        let label_w: Vec<f32> = labels
            .iter()
            .map(|l| self.width(l, PX, Weight::Medium))
            .collect();
        let places = tab_places(&label_w, view.w);
        let line = places.last().map_or(0.0, |(x, w)| x + w);
        let max = (line - view.w).max(0.0);
        let (k_roll, k_aim, k_shown) = (id ^ 0x7ab0, id ^ 0x7ab1, id ^ 0x7ab2);
        let roll = self.scroll.get(&k_roll).copied().unwrap_or(0.0);
        let mut aim = self.scroll.get(&k_aim).copied().unwrap_or(roll);
        // (a tab chosen from elsewhere, or the first frame: rolled into view)
        let sel = (*selected).min(places.len().saturating_sub(1));
        if self.scroll.get(&k_shown).copied() != Some(sel as f32) {
            if let Some(&(x, w)) = places.get(sel) {
                aim = roll_to_show(aim, x, w, view.w, max, 24.0);
            }
            self.scroll.insert(k_shown, sel as f32);
        }
        let wheel = self.input.wheel;
        if max > 0.0 && self.hover(r) && wheel != Vec2::ZERO && !self.wheel_taken {
            let turn = if wheel.x.abs() > wheel.y.abs() {
                wheel.x
            } else {
                wheel.y
            };
            aim -= turn * 42.0;
            self.wheel_taken = true;
        }
        let aim = aim.clamp(0.0, max);
        self.scroll.insert(k_aim, aim);
        let k = 1.0 - (-self.dt / 0.07).exp();
        let roll = if (aim - roll).abs() < 0.3 {
            aim
        } else {
            roll + (aim - roll) * k
        };
        self.scroll.insert(k_roll, roll);

        self.push_clip(view, 4.0);
        // (the chosen one lifted a layer, an accent line along its foot)
        if let Some(&(x, w)) = places.get(sel) {
            let at = self.anim(id, x, 0.07);
            let aw = self.anim(id ^ 1, w, 0.07);
            let knob = Rect::new(view.x + at - roll, r.y + 3.0, aw, r.h - 6.0);
            self.p().rounded(knob, CONTROL_RADIUS, SELECTED);
            self.p().rounded(
                Rect::new(knob.x + 1.0, knob.bottom() - 2.0, knob.w - 2.0, 2.0),
                1.0,
                accent(),
            );
        }
        let mut changed = false;
        for (n, (l, &(x, w))) in labels.iter().zip(&places).enumerate() {
            let cell = Rect::new(view.x + x - roll, r.y, w, r.h);
            if cell.right() <= view.x || cell.x >= view.right() {
                continue;
            }
            // (only the part of a tab inside the line takes a click)
            let (h, _, clicked) = self.interact(id ^ (n as u64 + 11), intersect(cell, view));
            if clicked && *selected != n {
                *selected = n;
                changed = true;
            }
            let c = if *selected == n {
                TEXT
            } else if h {
                TEXT_SOFT
            } else {
                TEXT_DIM
            };
            self.text_in(
                l,
                cell.pad(TAB_PAD - 2.0, 0.0),
                PX,
                Weight::Medium,
                c,
                Align::Center,
            );
        }
        // (a soft edge on a side where more tabs lie)
        let fade = 22.0;
        if roll > 0.5 {
            let e = Rect::new(view.x, r.y + 1.0, fade, r.h - 2.0);
            self.p().gradient_h(e, FIELD, FIELD.alpha(0.0));
        }
        if roll < max - 0.5 {
            let e = Rect::new(view.right() - fade, r.y + 1.0, fade, r.h - 2.0);
            self.p().gradient_h(e, FIELD.alpha(0.0), FIELD);
        }
        self.pop_clip();
        changed
    }

    /// A tooltip for each button of a [`Ui::segmented`] drawn in `r`, in order (after the
    /// mouse rests on it, as every tooltip).
    pub fn segmented_tips(&mut self, r: Rect, tips: &[&str]) {
        let n = tips.len().max(1);
        let w = r.w / n as f32;
        for (k, t) in tips.iter().enumerate() {
            if !t.is_empty() {
                self.tooltip(Rect::new(r.x + w * k as f32, r.y, w, r.h), t);
            }
        }
    }

    /// A dropdown: shows the chosen option, opens a list over everything else.
    pub fn select(
        &mut self,
        name: &str,
        r: Rect,
        selected: &mut usize,
        options: &[String],
    ) -> bool {
        self.select_with(name, r, selected, options, false)
    }

    /// [`Ui::select`] of options that are not the interface's own words (the game's
    /// manufacturers, vehicles, paints): drawn as they are, not translated.
    pub fn select_as_is(
        &mut self,
        name: &str,
        r: Rect,
        selected: &mut usize,
        options: &[String],
    ) -> bool {
        self.select_with(name, r, selected, options, true)
    }

    /// Whether a dropdown's list is open (it takes every click until it closes).
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Close the open dropdown's list without choosing (its window went away).
    pub fn close_popup(&mut self) {
        self.popup = None;
    }

    fn select_with(
        &mut self,
        name: &str,
        r: Rect,
        selected: &mut usize,
        options: &[String],
        as_is: bool,
    ) -> bool {
        let id = id_of(name);
        let mut changed = false;
        if let Some(p) = self.popup.as_mut().filter(|p| p.id == id) {
            if let Some(k) = p.picked.take() {
                if k != *selected && k < options.len() {
                    *selected = k;
                    changed = true;
                }
                self.popup = None;
            }
        }
        let (h, _, clicked) = self.interact_key(id, r);
        let open = self.popup.as_ref().map(|p| p.id == id).unwrap_or(false);
        let t = self.anim(id, if h || open { 1.0 } else { 0.0 }, 0.08);
        self.p().rounded(r, CONTROL_RADIUS, FIELD.mix(HOVER, t));
        self.p().rounded_border(r, CONTROL_RADIUS, 1.0, EDGE);
        field_line(self, r, open);
        let txt = options.get(*selected).cloned().unwrap_or_default();
        let tr = Rect::new(r.x + 12.0, r.y, r.w - 40.0, r.h);
        if as_is {
            self.text_in_as_is(&txt, tr, 13.0, Weight::Regular, TEXT);
        } else {
            self.text_in_tip(&txt, tr, 13.0, Weight::Regular, TEXT, Align::Left);
        }
        let rot = self.anim(id ^ 9, if open { 1.0 } else { 0.0 }, 0.08);
        self.icon(
            if rot > 0.5 {
                "expand_less"
            } else {
                "expand_more"
            },
            Vec2::new(r.right() - 18.0, r.center().y),
            20.0,
            if h { TEXT } else { TEXT_DIM },
        );
        if clicked {
            // (a phone's tap can come twice - as a touch and as the mouse click made of it:
            // the second one closed the list it had just opened)
            if open && self.popup.as_ref().is_some_and(|p| p.opened >= 1.0) {
                self.popup = None;
            } else if open {
            } else {
                let sel = (*selected).min(options.len().saturating_sub(1));
                let mut p = Popup {
                    id,
                    anchor: r,
                    options: options.to_vec(),
                    selected: sel,
                    scroll: 0.0,
                    opened: 0.0,
                    picked: None,
                    drag: None,
                    query: String::new(),
                    as_is,
                };
                // the chosen option in view
                let row = 34.0;
                let visible = popup_rect(&p, self.size).h;
                p.scroll = ((sel as f32 + 0.5) * row - visible * 0.5)
                    .clamp(0.0, (options.len() as f32 * row - visible).max(0.0));
                self.popup = Some(p);
                self.date_popup = None;
            }
        } else if let Some(p) = self.popup.as_mut().filter(|p| p.id == id) {
            // the options may change while it is open
            p.options = options.to_vec();
            p.anchor = r;
        }
        changed
    }

    /// A text field. Returns true when the text changed.
    pub fn text_input(
        &mut self,
        name: &str,
        r: Rect,
        value: &mut String,
        placeholder: &str,
        icon: Option<&str>,
    ) -> bool {
        self.text_input_end(name, r, value, placeholder, icon, 0.0)
    }

    /// [`Ui::text_input`] with its last `end` points left to a button drawn inside the field
    /// afterwards (a calendar's, as Windows' date field has it): the field's frame spans all
    /// of `r`, the typing and the clicks only the rest.
    pub fn text_input_end(
        &mut self,
        name: &str,
        r: Rect,
        value: &mut String,
        placeholder: &str,
        icon: Option<&str>,
        end: f32,
    ) -> bool {
        let id = id_of(name);
        let (h, _, _) = self.interact(id, Rect::new(r.x, r.y, (r.w - end).max(0.0), r.h));
        if h {
            self.cursor = winit::window::CursorIcon::Text;
        }
        if h && self.input.pressed {
            self.focus = Some(id);
            self.text_click.insert(id, self.input.mouse.x);
        } else if self.input.pressed && self.focus == Some(id) && !h {
            self.focus = None;
        }
        let focused = self.focus == Some(id);
        let before = value.clone();
        let click_x = self.text_click.remove(&id);
        if focused {
            let (mut caret, mut moved) = self
                .caret
                .get(&id)
                .copied()
                .unwrap_or((value.chars().count(), self.time));
            let n = value.chars().count();
            caret = caret.min(n);
            let byte =
                |s: &str, c: usize| s.char_indices().nth(c).map(|(b, _)| b).unwrap_or(s.len());
            for k in self.input.keys.clone() {
                match k {
                    Key::Left => caret = caret.saturating_sub(1),
                    Key::Right => caret = (caret + 1).min(value.chars().count()),
                    Key::Home => caret = 0,
                    Key::End => caret = value.chars().count(),
                    Key::Backspace => {
                        if let Some(&(a, b)) = self.selection.get(&id) {
                            let (start, end) = (a.min(b), a.max(b));
                            if start != end {
                                let b0 = byte(value, start);
                                let b1 = byte(value, end);
                                value.replace_range(b0..b1, "");
                                caret = start;
                                self.selection.insert(id, (caret, caret));
                            } else if caret > 0 {
                                let b0 = byte(value, caret - 1);
                                let b1 = byte(value, caret);
                                value.replace_range(b0..b1, "");
                                caret -= 1;
                            }
                        } else if caret > 0 {
                            let b0 = byte(value, caret - 1);
                            let b1 = byte(value, caret);
                            value.replace_range(b0..b1, "");
                            caret -= 1;
                        }
                    }
                    Key::Delete => {
                        if let Some(&(a, b)) = self.selection.get(&id) {
                            let (start, end) = (a.min(b), a.max(b));
                            if start != end {
                                let b0 = byte(value, start);
                                let b1 = byte(value, end);
                                value.replace_range(b0..b1, "");
                                caret = start;
                                self.selection.insert(id, (caret, caret));
                            } else if caret < value.chars().count() {
                                let b0 = byte(value, caret);
                                let b1 = byte(value, caret + 1);
                                value.replace_range(b0..b1, "");
                            }
                        } else if caret < value.chars().count() {
                            let b0 = byte(value, caret);
                            let b1 = byte(value, caret + 1);
                            value.replace_range(b0..b1, "");
                        }
                    }
                    Key::SelectAll => {
                        self.selection.insert(id, (0, value.chars().count()));
                        caret = value.chars().count();
                    }
                    Key::Copy => self.clipboard_out = Some(value.clone()),
                    Key::Cut => {
                        self.clipboard_out = Some(value.clone());
                        value.clear();
                        caret = 0;
                    }
                    Key::Paste => {
                        if let Some(t) = self.clipboard_in.clone() {
                            let t: String = t.chars().filter(|c| !c.is_control()).collect();
                            let b = byte(value, caret);
                            value.insert_str(b, &t);
                            caret += t.chars().count();
                        }
                    }
                    Key::Enter | Key::Escape => self.focus = None,
                    _ => {}
                }
                moved = self.time;
            }
            if !self.input.text.is_empty() {
                let t: String = self
                    .input
                    .text
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();

                if let Some(&(a, b)) = self.selection.get(&id) {
                    let (start, end) = (a.min(b), a.max(b));

                    if start != end {
                        let b0 = byte(value, start);
                        let b1 = byte(value, end);
                        value.replace_range(b0..b1, "");
                        caret = start;
                    }
                }

                let b = byte(value, caret);
                value.insert_str(b, &t);
                caret += t.chars().count();
                self.selection.insert(id, (caret, caret));
                moved = self.time;
            }
            self.caret.insert(id, (caret, moved));
        }
        let t = self.anim(
            id,
            if focused {
                1.0
            } else if h {
                0.5
            } else {
                0.0
            },
            0.08,
        );
        self.p()
            .rounded(r, CONTROL_RADIUS, FIELD.mix(HOVER, t * 0.5));
        self.p().rounded_border(r, CONTROL_RADIUS, 1.0, EDGE);
        field_line(self, r, focused);
        let mut x = r.x + 12.0;
        if let Some(i) = icon {
            self.icon(i, Vec2::new(x + 8.0, r.center().y), 18.0, TEXT_DIM);
            x += 24.0;
        }
        let inner = Rect::new(x, r.y, r.right() - end - x - 10.0, r.h);
        self.push_clip(inner, 0.0);
        let px = 13.0;

        if let Some(click_x) = click_x {
            let local_x = (click_x - inner.x).clamp(0.0, inner.w);

            let mut best = 0;
            let mut best_dist = f32::MAX;

            for i in 0..=value.chars().count() {
                let upto: String = value.chars().take(i).collect();
                let cx = self.width(&upto, px, Weight::Regular);
                let dist = (cx - local_x).abs();

                if dist < best_dist {
                    best_dist = dist;
                    best = i;
                }
            }

            self.caret.insert(id, (best, self.time));
            self.selection.insert(id, (best, best));
        }
        if self.focus == Some(id) && self.input.down {
            let mouse_x = self.input.mouse.x;
            let local_x = (mouse_x - inner.x).clamp(0.0, inner.w);

            let mut best = 0;
            let mut best_dist = f32::MAX;

            for i in 0..=value.chars().count() {
                let upto: String = value.chars().take(i).collect();
                let cx = self.width(&upto, px, Weight::Regular);
                let dist = (cx - local_x).abs();

                if dist < best_dist {
                    best_dist = dist;
                    best = i;
                }
            }

            if let Some(&(anchor, _)) = self.selection.get(&id) {
                self.selection.insert(id, (anchor, best));
                self.caret.insert(id, (best, self.time));
            }
        }
        if value.is_empty() && !focused {
            self.text_in(
                placeholder,
                inner,
                px,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        } else {
            let (caret, moved) = self.caret.get(&id).copied().unwrap_or((0, 0.0));
            let upto: String = value.chars().take(caret).collect();
            let cw = self.width(&upto, px, Weight::Regular);
            if let Some(&(a, b)) = self.selection.get(&id) {
                let start = a.min(b);
                let end = a.max(b);

                if start != end {
                    let before: String = value.chars().take(start).collect();
                    let selected: String = value.chars().skip(start).take(end - start).collect();

                    let sx = self.width(&before, px, Weight::Regular);
                    let sw = self.width(&selected, px, Weight::Regular);

                    self.p().rect(
                        Rect::new(inner.x + sx, r.y + 5.0, sw, r.h - 10.0),
                        accent().alpha(0.35),
                    );
                }
            }
            // keep the caret in view
            let shift = (cw - inner.w + 4.0).max(0.0);
            self.text_in(
                value,
                Rect::new(inner.x - shift, inner.y, inner.w + shift + 2000.0, inner.h),
                px,
                Weight::Regular,
                TEXT,
                Align::Left,
            );
            if focused
                && self.selection.get(&id).is_none_or(|&(a, b)| a == b)
                && ((self.time - moved) % 1.0) < 0.55
            {
                self.p().rect(
                    Rect::new(inner.x - shift + cw + 0.5, r.center().y - 8.5, 1.5, 17.0),
                    accent(),
                );
            }
        }
        if value.is_empty() {
            self.text_in(
                placeholder,
                inner,
                px,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        }
        self.pop_clip();
        // (a value wider than the box, with no caret to follow: the whole of it on hover)
        if !focused
            && !value.is_empty()
            && self.fonts.width_as_is(value, px, Weight::Regular) > inner.w
        {
            self.tooltip_whole(r, value);
        }
        *value != before
    }

    /// Hours and minutes with arrows (and the wheel over either).
    pub fn time_field(&mut self, name: &str, r: Rect, minutes: &mut i32) -> bool {
        let before = *minutes;
        self.p().rounded(r, 6.0, FIELD);
        self.p().rounded_border(r, 6.0, 1.0, EDGE);
        let half = (r.w - 16.0) * 0.5;
        for (k, (unit, step)) in [(60, 60), (1, 5)].iter().enumerate() {
            let cell = Rect::new(r.x + k as f32 * (half + 16.0), r.y, half, r.h);
            let id = id_of(&format!("{name}.{k}"));
            let (h, _, _) = self.interact(id, cell);
            if h && self.input.wheel.y.abs() > 0.0 && !self.wheel_taken && !self.input.touch {
                *minutes += self.input.wheel.y.signum() as i32 * if *unit == 60 { 60 } else { 5 };
                self.wheel_taken = true;
            }
            let v = if *unit == 60 {
                minutes.rem_euclid(1440) / 60
            } else {
                minutes.rem_euclid(60)
            };
            self.text_in(
                &format!("{v:02}"),
                Rect::new(cell.x + 8.0, cell.y, cell.w - 30.0, cell.h),
                17.0,
                Weight::Medium,
                TEXT,
                Align::Center,
            );
            let up = Rect::new(cell.right() - 24.0, cell.y + 3.0, 20.0, cell.h * 0.5 - 3.0);
            let down = Rect::new(
                cell.right() - 24.0,
                cell.center().y,
                20.0,
                cell.h * 0.5 - 3.0,
            );
            let (hu, _, cu) = self.interact(id ^ 1, up);
            let (hd, _, cd) = self.interact(id ^ 2, down);
            self.icon(
                "expand_less",
                up.center(),
                16.0,
                if hu { TEXT } else { TEXT_FAINT },
            );
            self.icon(
                "expand_more",
                down.center(),
                16.0,
                if hd { TEXT } else { TEXT_FAINT },
            );
            if cu {
                *minutes += step;
            }
            if cd {
                *minutes -= step;
            }
        }
        self.text_in(
            ":",
            Rect::new(r.x + half, r.y, 16.0, r.h - 2.0),
            17.0,
            Weight::Medium,
            TEXT_DIM,
            Align::Center,
        );
        *minutes = minutes.rem_euclid(1440);
        *minutes != before
    }

    /// A date field (YYYY-MM-DD) with a calendar that opens under it.
    pub fn date_field(&mut self, name: &str, r: Rect, date: &mut String) -> bool {
        self.date_control(name, r, date, true)
    }

    /// Only the calendar's button, for a date typed beside it (YYYY-MM-DD): the calendar opens
    /// under `r`.
    pub fn calendar_button(&mut self, name: &str, r: Rect, date: &mut String) -> bool {
        let changed = self.date_control(name, r, date, false);
        if self.auto_tips {
            self.tooltip(r, "Choose a date");
        }
        changed
    }

    fn date_control(&mut self, name: &str, r: Rect, date: &mut String, field: bool) -> bool {
        let id = id_of(name);
        let mut changed = false;
        if let Some(p) = self.date_popup.as_mut().filter(|p| p.id == id) {
            if let Some((y, m, d)) = p.picked.take() {
                *date = format!("{y:04}-{m:02}-{d:02}");
                changed = true;
                self.date_popup = None;
            }
        }
        let (h, _, clicked) = self.interact_key(id, r);
        let open = self
            .date_popup
            .as_ref()
            .map(|p| p.id == id)
            .unwrap_or(false);
        let t = self.anim(id, if h || open { 1.0 } else { 0.0 }, 0.08);
        let (y, m, d) = parse_date(date);
        if !field {
            if t > 0.01 {
                self.p().rounded(r, CONTROL_RADIUS, HOVER.alpha(t));
            }
            let c = if open { accent() } else { TEXT_DIM };
            self.icon("o-calendar", r.center(), 16.0, c);
        }
        if field {
            self.p().rounded(r, 6.0, FIELD.mix(HOVER, t));
            self.p()
                .rounded_border(r, 6.0, 1.0, if open { accent().alpha(0.7) } else { EDGE });
            self.icon(
                "calendar_month",
                Vec2::new(r.x + 20.0, r.center().y),
                17.0,
                TEXT_DIM,
            );
            let shown = format!("{} {} {}", d, MONTHS[(m as usize).clamp(1, 12) - 1], y);
            self.text_in(
                &shown,
                Rect::new(r.x + 38.0, r.y, r.w - 60.0, r.h),
                13.0,
                Weight::Regular,
                TEXT,
                Align::Left,
            );
            self.icon(
                "expand_more",
                Vec2::new(r.right() - 18.0, r.center().y),
                20.0,
                TEXT_DIM,
            );
        }
        if clicked {
            if open {
                self.date_popup = None;
            } else {
                self.date_popup = Some(DatePopup {
                    id,
                    anchor: r,
                    year: y,
                    month: m,
                    current: (y, m, d),
                    picked: None,
                    opened: 0.0,
                });
                self.popup = None;
            }
        }
        changed
    }

    /// A progress bar (0..1), animated stripes while `busy`.
    pub fn progress(&mut self, r: Rect, frac: f32, busy: bool) {
        self.p().rounded(r, r.h * 0.5, Color::rgba(50, 50, 50, 1.0));
        let w = (r.w * frac.clamp(0.0, 1.0)).max(r.h);
        self.p()
            .rounded(Rect::new(r.x, r.y, w, r.h), r.h * 0.5, accent());
        if busy {
            let x = r.x + ((self.time * 0.6) % 1.0) * (w + 60.0) - 60.0;
            self.push_clip(Rect::new(r.x, r.y, w, r.h), r.h * 0.5);
            self.p().gradient_h(
                Rect::new(x, r.y, 60.0, r.h),
                Color::WHITE.alpha(0.0),
                Color::WHITE.alpha(0.15),
            );
            self.pop_clip();
        }
    }

    /// A vertical list that scrolls: `body` draws the rows given the offset and returns the
    /// content height. Draws a thin scrollbar.
    pub fn scroll_area(&mut self, name: &str, r: Rect, body: &mut dyn FnMut(&mut Ui, Rect) -> f32) {
        let id = id_of(name);
        let off = self.scroll.get(&id).copied().unwrap_or(0.0);
        self.push_clip(r, 6.0);
        let content = body(self, Rect::new(r.x, r.y - off, r.w, r.h));
        self.pop_clip();
        self.scroll_keep(name, r, content);
    }

    /// The scrolling of such a view: the bar, the wheel, and its own easing towards where it
    /// was sent. `content` is what the rows came to, all of them.
    pub fn scroll_keep(&mut self, name: &str, r: Rect, content: f32) {
        let id = id_of(name);
        let off = self.scroll.get(&id).copied().unwrap_or(0.0);
        let max = (content - r.h).max(0.0);
        let mut target = self.scroll.get(&(id ^ 0xabc)).copied().unwrap_or(off);
        if self.hover(r) && self.input.wheel.y.abs() > 0.0 && !self.wheel_taken {
            // what the list cannot use (it is at its end) goes on to the list or page
            // around it: a finger on a list at its end scrolls the phone's page on
            let want = target - self.input.wheel.y * 42.0;
            let left = want - want.clamp(0.0, max);
            target = want - left;
            if left.abs() < 0.5 {
                self.wheel_taken = true;
            } else {
                self.input.wheel.y = -left / 42.0;
            }
        }
        // dragging the bar
        if max > 0.0 {
            let bar_h = (r.h * r.h / content).max(28.0);
            let bar_y = r.y + (r.h - bar_h) * (off / max);
            let bar = Rect::new(r.right() - 5.0, bar_y, 4.0, bar_h);
            let (h, held, _) =
                self.interact(id ^ 0xdef, Rect::new(bar.x - 6.0, bar.y, 14.0, bar.h));
            if held {
                target = ((self.input.mouse.y - r.y - bar_h * 0.5) / (r.h - bar_h).max(1.0)) * max;
            }
            let t = self.anim(
                id ^ 0x77,
                if h || held || self.hover(r) { 1.0 } else { 0.0 },
                0.15,
            );
            self.p()
                .rounded(bar, 2.0, Color::WHITE.alpha(0.10 + 0.25 * t));
        }
        target = target.clamp(0.0, max);
        self.scroll.insert(id ^ 0xabc, target);
        let k = 1.0 - (-self.dt / 0.07).exp();
        let now = off + (target - off) * k;
        self.scroll.insert(
            id,
            if (now - target).abs() < 0.3 {
                target
            } else {
                now
            },
        );
    }

    /// Scroll the list `name` to show a row at `y..y+h` of its content (a newly chosen row).
    pub fn scroll_to(&mut self, name: &str, y: f32, h: f32, view_h: f32) {
        let id = id_of(name);
        let t = self.scroll.get(&(id ^ 0xabc)).copied().unwrap_or(0.0);
        let t = if y < t {
            y
        } else if y + h > t + view_h {
            y + h - view_h
        } else {
            t
        };
        self.scroll.insert(id ^ 0xabc, t.max(0.0));
    }

    /// A row of a list: hover highlight, the chosen one marked. Returns clicked.
    pub fn row(&mut self, name: &str, r: Rect, selected: bool) -> bool {
        self.row_id(id_of(name), r, selected)
    }

    /// [`Ui::row`] by an id the caller made: a long list numbers its rows with
    /// [`id_nth`] and builds no name for each.
    pub fn row_id(&mut self, id: Id, r: Rect, selected: bool) -> bool {
        let (h, _, clicked) = self.interact_key(id, r);
        let t = self.anim(id, if h { 1.0 } else { 0.0 }, 0.08);
        let s = self.anim(id ^ 4, if selected { 1.0 } else { 0.0 }, 0.1);
        if s > 0.01 {
            self.p().rounded(r, 6.0, SELECTED.alpha(s));
            self.p().rounded(
                Rect::new(r.x, r.y + 8.0, 2.0, r.h - 16.0),
                1.0,
                accent().alpha(s),
            );
        } else if t > 0.01 {
            self.p().rounded(r, 6.0, HOVER.alpha(t));
        }
        clicked
    }

    /// Small coloured tag.
    pub fn badge(&mut self, at: Vec2, text: &str, c: Color) -> f32 {
        let w = self.width(text, 10.0, Weight::Bold) + 10.0;
        let r = Rect::new(at.x, at.y, w, 16.0);
        self.p().rounded(r, 4.0, c.alpha(0.14));
        self.text_in(text, r, 10.0, Weight::Bold, c, Align::Center);
        w
    }

    // --- end of frame -----------------------------------------------------------------

    /// Draw the popups and tooltip over everything and hand the layers over.
    pub fn finish(&mut self) -> (Vec<Layer>, Vec<Vertex>, Vec<(std::ops::Range<u32>, usize)>) {
        self.clip_stack.clear();
        self.fade = 1.0;
        self.fade_stack.clear();
        self.push_layer(Rect::new(0.0, 0.0, self.size.x, self.size.y), 0.0);
        self.draw_popup();
        self.draw_date_popup();
        if let Some((t, at)) = self.tooltip.take() {
            let raw = std::mem::take(&mut self.tooltip_raw);
            let shown = |ui: &Ui, t: &str| {
                if raw {
                    ui.fonts.width_as_is(t, 12.5, Weight::Medium)
                } else {
                    ui.width(t, 12.5, Weight::Medium)
                }
            };
            let w = (shown(self, &t) + 20.0).min(360.0);
            // (a text that fits on one line is laid out with a pixel to spare: measured word
            // by word it can come out a hair wider than whole, and "Open Setup" broke in two)
            let wrap_w = w - 19.0;
            let lines = raw.then(|| self.wrap_as_is(&t, wrap_w, 12.5, Weight::Medium));
            let h = match &lines {
                Some(l) => l.len() as f32 * self.fonts.size(12.5) * 1.38,
                None => self.paragraph_height(&t, wrap_w, 12.5, Weight::Medium),
            } + 12.0;
            let mut r = Rect::new(at.x + 14.0, at.y + 18.0, w, h);
            if r.right() > self.size.x - 8.0 {
                r.x = self.size.x - 8.0 - r.w;
            }
            if r.bottom() > self.size.y - 8.0 {
                r.y = at.y - 12.0 - r.h;
            }
            // (it fades in rising 4 px, each time it shows another text)
            let a = self.appear(id_of(&t) ^ 0x7001_7100, MOTION_FAST);
            r.y += 4.0 * (1.0 - a);
            self.push_fade(a);
            self.p().rounded(r, 6.0, Color::rgba(34, 34, 34, 1.0));
            self.p()
                .rounded_border(r, 7.0, 1.0, Color::WHITE.alpha(0.1));
            match lines {
                Some(lines) => {
                    let sz = self.fonts.size(12.5);
                    for (k, l) in lines.iter().enumerate() {
                        self.text_as_is(
                            l,
                            Vec2::new(r.x + 10.0, r.y + 4.0 + sz + k as f32 * sz * 1.38),
                            12.5,
                            Weight::Medium,
                            TEXT_SOFT,
                            Align::Left,
                        );
                    }
                }
                None => {
                    self.paragraph(
                        &t,
                        Vec2::new(r.x + 10.0, r.y + 4.0),
                        wrap_w,
                        12.5,
                        Weight::Medium,
                        TEXT_SOFT,
                    );
                }
            }
            self.pop_fade();
        }
        if let Some(r) = self.nav.ring() {
            self.p().rounded_border(r, 8.0, 2.0, accent());
        }
        let mut layers = Vec::new();
        let mut verts = Vec::new();
        let mut ranges: Vec<(std::ops::Range<u32>, usize)> = Vec::new();
        // (the GPU side draws 256 layers at most and drops the rest: a list of 242 trips
        // made a layer for every field of every row, hidden or not, and the rail, the
        // buttons under it and the status bar were never drawn, #666. A layer whose clip
        // shows nothing is left out, one that clips as the layer before it joins it.)
        let same = |a: &Layer, b: &Layer| {
            a.clip == b.clip
                && a.radius == b.radius
                && a.viewport == b.viewport
                && a.opacity == b.opacity
                && a.px_scale == b.px_scale
                && a.view_proj == b.view_proj
        };
        for (l, p, tex) in self.layers.drain(..) {
            if p.verts.is_empty() || l.clip[2] <= l.clip[0] || l.clip[3] <= l.clip[1] {
                continue;
            }
            let a = verts.len() as u32;
            verts.extend(p.verts);
            match (layers.last(), ranges.last_mut()) {
                (Some(last), Some((range, last_tex)))
                    if *last_tex == tex && same(last, &l) && range.end == a =>
                {
                    range.end = verts.len() as u32
                }
                _ => {
                    layers.push(l);
                    ranges.push((a..verts.len() as u32, tex));
                }
            }
        }
        // the input of this frame is used up
        self.discard_input();
        (layers, verts, ranges)
    }

    /// Forget the clicks, keys and text since the last frame (used up by a frame, or come
    /// while nothing was drawn).
    pub fn discard_input(&mut self) {
        self.input.pressed = false;
        self.input.released = false;
        self.input.right_pressed = false;
        self.input.wheel = Vec2::ZERO;
        self.input.text.clear();
        self.input.keys.clear();
        self.input.raw_key = None;
        self.input.double_click = false;
    }

    fn draw_popup(&mut self) {
        let Some(mut p) = self.popup.take() else {
            return;
        };
        let r = popup_rect(&p, self.size);
        // the tap that opened the list must not also pick from it (on a small screen the
        // list lies under the finger)
        let fresh = p.opened < 0.5;
        p.opened = (p.opened + self.dt / 0.3).min(1.0);
        let e = 1.0 - (1.0 - p.opened).powi(3);
        let rr = Rect::new(r.x, r.y - 6.0 * (1.0 - e), r.w, r.h);
        self.p().rounded(rr, 8.0, Color::rgba(28, 28, 28, e));
        self.p()
            .rounded_border(rr, 8.0, 1.0, Color::WHITE.alpha(0.1 * e));
        let row = 34.0;
        let shown = p.shown();
        // (what was typed, over the options it leaves)
        let head = if p.query.is_empty() { 0.0 } else { row };
        let content = shown.len() as f32 * row + head;
        let max = (content - rr.h + 8.0).max(0.0);
        if rr.contains(self.input.mouse) && self.input.wheel.y.abs() > 0.0 {
            p.scroll = (p.scroll - self.input.wheel.y * 40.0).clamp(0.0, max);
        }
        // the scrollbar: its thumb is dragged, a press on the track beside it jumps there
        let bar_h = (rr.h * rr.h / content.max(1.0)).max(24.0);
        let track = Rect::new(rr.right() - 14.0, rr.y, 14.0, rr.h);
        if max > 0.0 {
            if self.input.pressed && !fresh && track.contains(self.input.mouse) {
                let y = rr.y + (rr.h - bar_h) * (p.scroll / max.max(1.0));
                let inside = self.input.mouse.y - y;
                p.drag = Some(if (0.0..=bar_h).contains(&inside) {
                    inside
                } else {
                    bar_h * 0.5
                });
            }
            if let Some(grab) = p.drag {
                let at = (self.input.mouse.y - grab - rr.y) / (rr.h - bar_h).max(1.0);
                p.scroll = (at * max).clamp(0.0, max);
            }
        }
        let dragging = p.drag.is_some();
        if !self.input.down || self.input.released {
            p.drag = None;
        }
        self.push_clip(rr.inset(4.0), 8.0);
        if head > 0.0 {
            let y = rr.y + 4.0 - p.scroll;
            self.icon(
                "search",
                Vec2::new(rr.x + 22.0, y + row * 0.5),
                16.0,
                TEXT_DIM,
            );
            let caret = if (self.time * 2.0) as i64 % 2 == 0 {
                "|"
            } else {
                ""
            };
            self.text_in(
                &format!("{}{caret}", p.query),
                Rect::new(rr.x + 38.0, y, rr.w - 60.0, row),
                13.0,
                Weight::Medium,
                TEXT,
                Align::Left,
            );
            if shown.is_empty() {
                self.text_in(
                    "Nothing found",
                    Rect::new(rr.x + 14.0, y + row, rr.w - 28.0, row),
                    13.0,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Left,
                );
            }
        }
        for (n, &k) in shown.iter().enumerate() {
            let o = &p.options[k];
            let y = rr.y + 4.0 + head + n as f32 * row - p.scroll;
            if y + row < rr.y || y > rr.bottom() {
                continue;
            }
            let cell = Rect::new(rr.x + 4.0, y, rr.w - 8.0, row);
            let h = cell.contains(self.input.mouse)
                && rr.contains(self.input.mouse)
                && !dragging
                && !(max > 0.0 && track.contains(self.input.mouse));
            if k == p.selected {
                self.p().rounded(cell, 5.0, SELECTED);
                self.icon(
                    "check",
                    Vec2::new(cell.right() - 16.0, cell.center().y),
                    15.0,
                    accent(),
                );
            } else if h {
                self.p().rounded(cell, 5.0, HOVER);
            }
            let text_r = Rect::new(cell.x + 10.0, cell.y, cell.w - 36.0, cell.h);
            if p.as_is {
                self.text_in_as_is(o, text_r, 13.0, Weight::Regular, TEXT);
            } else {
                self.text_in(o, text_r, 13.0, Weight::Regular, TEXT, Align::Left);
            }
            if h {
                // (an option cut to the list's width: the whole of it, once the mouse rests)
                let whole = if p.as_is {
                    std::borrow::Cow::Borrowed(o.as_str())
                } else {
                    crate::tr(o)
                };
                if self.fonts.width_as_is(&whole, 13.0, Weight::Regular) > text_r.w + 0.5 {
                    let t = self.anim(id_of(&format!("poptip{k}")) ^ 0x55, 1.0, 0.4);
                    if t > 0.9 {
                        self.tooltip = Some((o.clone(), self.input.mouse));
                    }
                }
                self.cursor = winit::window::CursorIcon::Pointer;
                if self.input.released && !fresh {
                    p.picked = Some(k);
                }
            }
        }
        self.pop_clip();
        if max > 0.0 {
            let y = rr.y + (rr.h - bar_h) * (p.scroll / max.max(1.0));
            let wide = dragging || track.contains(self.input.mouse);
            let w = if wide { 5.0 } else { 3.0 };
            self.p().rounded(
                Rect::new(rr.right() - 2.0 - w, y, w, bar_h),
                w * 0.5,
                Color::WHITE.alpha(if wide { 0.5 } else { 0.3 }),
            );
        }
        if rr.contains(self.input.mouse) {
            self.over_ui = true;
        }
        self.popup = Some(p);
    }

    fn draw_date_popup(&mut self) {
        let Some(mut p) = self.date_popup.take() else {
            return;
        };
        let r = date_rect(&p, self.size);
        p.opened = (p.opened + self.dt / 0.12).min(1.0);
        let e = 1.0 - (1.0 - p.opened).powi(3);
        self.p().rounded(r, 8.0, Color::rgba(28, 28, 28, e));
        self.p()
            .rounded_border(r, 8.0, 1.0, Color::WHITE.alpha(0.1 * e));
        let m = self.input.mouse;
        let click = self.input.released;
        // month header with arrows
        let head = Rect::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 30.0);
        self.text_in(
            &format!("{} {}", MONTHS_LONG[p.month as usize - 1], p.year),
            head,
            14.0,
            Weight::Bold,
            TEXT,
            Align::Center,
        );
        let prev = Rect::new(head.x, head.y, 30.0, 30.0);
        let next = Rect::new(head.right() - 30.0, head.y, 30.0, 30.0);
        let py = Rect::new(head.x + 30.0, head.y, 30.0, 30.0);
        let ny = Rect::new(head.right() - 60.0, head.y, 30.0, 30.0);
        for (b, icon) in [
            (prev, "chevron_left"),
            (next, "chevron_right"),
            (py, "expand_more"),
            (ny, "expand_less"),
        ] {
            let h = b.contains(m);
            if h {
                self.p().rounded(b, 6.0, Color::WHITE.alpha(0.08));
                self.cursor = winit::window::CursorIcon::Pointer;
            }
            self.icon(icon, b.center(), 20.0, if h { accent() } else { TEXT_DIM });
        }
        if click && prev.contains(m) {
            if p.month == 1 {
                p.month = 12;
                p.year -= 1;
            } else {
                p.month -= 1;
            }
        }
        if click && next.contains(m) {
            if p.month == 12 {
                p.month = 1;
                p.year += 1;
            } else {
                p.month += 1;
            }
        }
        if click && py.contains(m) {
            p.year -= 1;
        }
        if click && ny.contains(m) {
            p.year += 1;
        }
        let cw = (r.w - 16.0) / 7.0;
        for (k, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .enumerate()
        {
            self.text_in(
                d,
                Rect::new(r.x + 8.0 + cw * k as f32, r.y + 42.0, cw, 18.0),
                11.0,
                Weight::Bold,
                if k >= 5 {
                    accent().alpha(0.8)
                } else {
                    TEXT_FAINT
                },
                Align::Center,
            );
        }
        let first = weekday(p.year, p.month, 1);
        let days = days_in_month(p.year, p.month);
        let chosen = Some(p.current);
        for d in 1..=days {
            let cell_k = first + d as i32 - 1;
            let (col, row) = (cell_k % 7, cell_k / 7);
            let cell = Rect::new(
                r.x + 8.0 + cw * col as f32,
                r.y + 62.0 + row as f32 * 30.0,
                cw,
                28.0,
            )
            .inset(1.5);
            let h = cell.contains(m);
            let is_chosen = chosen == Some((p.year, p.month, d));
            if is_chosen {
                self.p().rounded(cell, 7.0, accent());
            } else if h {
                self.p().rounded(cell, 7.0, Color::WHITE.alpha(0.09));
            }
            self.text_in(
                &d.to_string(),
                cell,
                12.5,
                Weight::Medium,
                if is_chosen {
                    Color::rgba(20, 16, 8, 1.0)
                } else {
                    TEXT
                },
                Align::Center,
            );
            if h {
                self.cursor = winit::window::CursorIcon::Pointer;
                if click {
                    p.picked = Some((p.year, p.month, d));
                }
            }
        }
        if r.contains(m) {
            self.over_ui = true;
        }
        self.date_popup = Some(p);
    }
}

/// The line under a text field or a dropdown, as Windows 11 draws them: a light hairline, the
/// accent and thicker while it has the keyboard or is open.
fn field_line(ui: &mut Ui, r: Rect, lit: bool) {
    let rad = corner(CONTROL_RADIUS);
    let (h, c) = if lit {
        (2.0, accent())
    } else {
        (1.0, FIELD_LINE)
    };
    ui.p()
        .rect(Rect::new(r.x + rad, r.bottom() - h, r.w - rad * 2.0, h), c);
}

/// A switch's outline when off, and its knob.
const TRACK_LINE: Color = Color::hex(0x8b909a);
const KNOB_OFF: Color = Color::hex(0xc5c9d1);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Normal,
    Danger,
    Ghost,
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn popup_rect(p: &Popup, size: Vec2) -> Rect {
    let row = 34.0;
    let h = (p.options.len() as f32 * row + 8.0).min(320.0);
    let below = p.anchor.bottom() + 6.0;
    let y = if below + h > size.y - 10.0 {
        (p.anchor.y - 6.0 - h).max(10.0)
    } else {
        below
    };
    Rect::new(p.anchor.x, y, p.anchor.w.max(200.0), h)
}

fn date_rect(p: &DatePopup, size: Vec2) -> Rect {
    let h = 62.0 + 6.0 * 30.0 + 8.0;
    let w = 280.0;
    let below = p.anchor.bottom() + 6.0;
    let y = if below + h > size.y - 10.0 {
        (p.anchor.y - 6.0 - h).max(10.0)
    } else {
        below
    };
    // (right-aligned to its control when it would run past the window's right edge)
    let x = if p.anchor.x + w > size.x - 10.0 {
        (p.anchor.right() - w).max(10.0)
    } else {
        p.anchor.x
    };
    Rect::new(x, y, w, h)
}

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
pub const MONTHS_LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn parse_date(s: &str) -> (i32, u32, u32) {
    let mut it = s.trim().split('-');
    let y = it.next().and_then(|x| x.parse().ok()).unwrap_or(1989);
    let m = it
        .next()
        .and_then(|x| x.parse().ok())
        .unwrap_or(5)
        .clamp(1, 12);
    let d = it
        .next()
        .and_then(|x| x.parse().ok())
        .unwrap_or(30)
        .clamp(1, 31);
    (y, m, d)
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// Day of the week, 0 = Monday.
pub fn weekday(y: i32, m: u32, d: u32) -> i32 {
    // Sakamoto
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let w = (y + y / 4 - y / 100 + y / 400 + t[(m - 1) as usize] + d as i32) % 7; // 0 = Sunday
    (w + 6) % 7
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long line is cut to the longest start that fits with its ellipsis, a short one is
    /// left as it is.
    #[test]
    fn a_long_line_is_cut_to_the_longest_start_that_fits() {
        let ui = Ui::new();
        let (px, w) = (12.5, Weight::Regular);
        let text =
            "Sceneryobjects/mossilva/outros/objetos julian/casa certo/texture/casgrupo_0.bmp";
        let whole = ui.fonts.width_as_is(text, px, w);
        assert_eq!(ui.cut_as_is(text, whole, px, w), text);
        let width = whole * 0.4;
        let cut = ui.cut_as_is(text, width, px, w);
        assert!(cut.ends_with('…') && cut.len() < text.len());
        assert!(ui.fonts.width_as_is(&cut, px, w) <= width);
        // one more letter would not fit
        let n = cut.chars().count() - 1;
        let longer: String = text.chars().take(n + 1).collect::<String>() + "…";
        assert!(ui.fonts.width_as_is(&longer, px, w) > width);
        assert_eq!(ui.cut_as_is(text, 0.5, px, w), "");
    }

    /// The calendar of a control at the window's right edge opens inside the window.
    #[test]
    fn the_calendar_stays_inside_the_window() {
        let at = |anchor: Rect| {
            let p = DatePopup {
                id: 1,
                anchor,
                year: 2026,
                month: 10,
                current: (2026, 10, 21),
                picked: None,
                opened: 0.0,
            };
            date_rect(&p, Vec2::new(1200.0, 800.0))
        };
        let r = at(Rect::new(1150.0, 100.0, 34.0, 34.0));
        assert!(r.right() <= 1190.0 && r.x >= 10.0, "{r:?}");
        assert_eq!(r.right(), 1184.0);
        // (one with room keeps its left edge on its control's)
        assert_eq!(at(Rect::new(100.0, 100.0, 200.0, 34.0)).x, 100.0);
    }

    #[test]
    fn list_visibility_respects_nested_clips_and_partial_rows() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.016);
        ui.push_clip(Rect::new(10.0, 50.0, 200.0, 100.0), 0.0);
        assert!(!ui.rect_visible(Rect::new(10.0, 0.0, 200.0, 50.0)));
        assert!(ui.rect_visible(Rect::new(10.0, 40.0, 200.0, 54.0)));
        assert!(!ui.rect_visible(Rect::new(10.0, 150.0, 200.0, 54.0)));
        ui.push_clip(Rect::new(10.0, 80.0, 200.0, 20.0), 0.0);
        assert!(!ui.rect_visible(Rect::new(10.0, 50.0, 200.0, 20.0)));
        assert!(ui.rect_visible(Rect::new(10.0, 90.0, 200.0, 54.0)));
        ui.pop_clip();
        assert!(ui.rect_visible(Rect::new(10.0, 50.0, 200.0, 20.0)));
    }

    /// A text cut to its box shows its whole once the mouse rests on it; one that fits does not.
    #[test]
    fn a_cut_text_shows_its_whole_in_a_tooltip() {
        let long = "A name that is far too long for the little box it is drawn in";
        let r = Rect::new(10.0, 10.0, 80.0, 20.0);
        let frames = |text: &str| {
            let mut ui = Ui::new();
            let mut tip = None;
            for _ in 0..20 {
                ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.1);
                ui.input.mouse = Vec2::new(40.0, 20.0);
                ui.text_in_tip(text, r, 13.0, Weight::Regular, TEXT, Align::Left);
                tip = ui.tooltip.clone().map(|t| t.0);
            }
            tip
        };
        assert_eq!(frames(long).as_deref(), Some(long));
        assert_eq!(frames("Short"), None);
    }

    /// A long name breaks onto a second line instead of being cut; one too long even for two
    /// ends in an ellipsis and shows its whole under the mouse; a short one stays on one line.
    #[test]
    fn a_long_name_takes_two_lines_before_it_is_cut() {
        let ui = Ui::new();
        let w = 180.0;
        let (one, cut) = ui.lines_as_is("Citaro", w, 13.0, Weight::Bold, 2);
        assert_eq!((one.len(), cut), (1, false));
        let name = "Millennium V MB O500U BT5 Voith DIWA";
        let (two, cut) = ui.lines_as_is(name, w, 13.0, Weight::Bold, 2);
        assert!(!cut, "{two:?}");
        assert_eq!(two.len(), 2);
        assert_eq!(two.join(" "), name);
        let long =
            "Millennium V Mercedes-Benz O-500UA Bluetec 5 Voith DIWA D884.5 four speed gearbox";
        let (two, cut) = ui.lines_as_is(long, w, 13.0, Weight::Bold, 2);
        assert!(cut);
        assert_eq!(two.len(), 2);
        assert!(two[1].ends_with('…'), "{two:?}");
        for line in &two {
            assert!(
                ui.fonts.width_as_is(line, 13.0, Weight::Bold) <= w,
                "{line}"
            );
        }
        let mut ui = Ui::new();
        let mut tip = None;
        for _ in 0..20 {
            ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.1);
            ui.input.mouse = Vec2::new(40.0, 22.0);
            let n = ui.text_lines_as_is(long, 10.0, 20.0, w, 13.0, Weight::Bold, TEXT, 2, 17.0);
            assert_eq!(n, 2);
            tip = ui.tooltip.clone().map(|t| t.0);
        }
        assert_eq!(tip.as_deref(), Some(long));
    }

    #[test]
    fn a_cut_label_shows_its_translation_in_the_tooltip() {
        fn lookup(lang: &str, text: &str) -> Option<String> {
            (lang == "xx" && text == "An English label too long for its little box")
                .then(|| "Eine übersetzte Beschriftung, viel zu lang für ihr Kästchen".to_string())
        }
        crate::i18n::set_lookup(lookup);
        crate::i18n::set_language("xx");
        let r = Rect::new(10.0, 10.0, 80.0, 20.0);
        let mut ui = Ui::new();
        let mut tip = None;
        for _ in 0..20 {
            ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.1);
            ui.input.mouse = Vec2::new(40.0, 20.0);
            ui.text_in_tip(
                "An English label too long for its little box",
                r,
                13.0,
                Weight::Regular,
                TEXT,
                Align::Left,
            );
            tip = ui.tooltip.clone().map(|t| t.0);
        }
        crate::i18n::set_language("");
        assert_eq!(
            tip.as_deref(),
            Some("Eine übersetzte Beschriftung, viel zu lang für ihr Kästchen")
        );
    }

    #[test]
    fn a_whole_name_tooltip_breaks_a_word_wider_than_a_line() {
        let ui = Ui::new();
        let path =
            "C:/Games/OMSI-2/Vehicles/Some_Very_Long_Vehicle_Folder_Name/model/body_lod0.o3d";
        let lines = ui.wrap_as_is(path, 120.0, 12.5, Weight::Medium);
        assert!(lines.len() > 1);
        assert_eq!(lines.concat(), path);
        assert!(lines
            .iter()
            .all(|l| ui.fonts.width_as_is(l, 12.5, Weight::Medium) <= 120.0));
    }

    #[test]
    fn calendar_arithmetic() {
        assert_eq!(weekday(2026, 9, 24), 3); // a Thursday
        assert_eq!(weekday(1989, 5, 30), 1); // a Tuesday
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(parse_date("1989-05-30"), (1989, 5, 30));
    }

    #[test]
    fn a_button_with_only_an_icon_has_it_in_the_middle() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(400.0, 300.0), 1.0, 1.0 / 60.0);
        let r = Rect::new(100.0, 100.0, 46.0, 46.0);
        ui.button("b", r, "", Some("chevron_left"), ButtonKind::Normal);
        // the icon is the only sprite drawn
        let xs: Vec<f32> = ui
            .p()
            .verts
            .iter()
            .filter(|v| v.mode == [0.0, 1.0])
            .map(|v| v.pos[0])
            .collect();
        assert!(!xs.is_empty());
        let middle = (xs.iter().cloned().fold(f32::MAX, f32::min)
            + xs.iter().cloned().fold(f32::MIN, f32::max))
            * 0.5;
        assert!(
            (middle - r.center().x).abs() <= 0.5,
            "the icon is at {middle}, the button's middle at {}",
            r.center().x
        );
    }

    /// A long list of fields in a scroll area (a tour of 242 trips) stays well under the
    /// 256 layers the GPU draws, so what comes after it - the rail - is drawn (#666).
    #[test]
    fn a_long_list_of_fields_leaves_layers_for_the_rest_of_the_page() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(1400.0, 900.0), 1.0, 1.0 / 60.0);
        let mut texts: Vec<String> = (0..242)
            .map(|k| format!("{}:{:02}", 4 + k / 60, k % 60))
            .collect();
        let options = vec!["a".to_string(), "b".to_string()];
        ui.scroll_area(
            "trips",
            Rect::new(300.0, 100.0, 900.0, 600.0),
            &mut |ui, v| {
                for (i, t) in texts.iter_mut().enumerate() {
                    let y = v.y + i as f32 * 42.0;
                    ui.text_input(
                        &format!("dep-{i}"),
                        Rect::new(v.x, y, 110.0, 36.0),
                        t,
                        "h:mm",
                        None,
                    );
                    let mut k = 0;
                    ui.select(
                        &format!("trip-{i}"),
                        Rect::new(v.x + 120.0, y, 200.0, 36.0),
                        &mut k,
                        &options,
                    );
                }
                242.0 * 42.0
            },
        );
        // the rail, last
        ui.p().rect(Rect::new(0.0, 0.0, 240.0, 900.0), Color::WHITE);
        let (layers, _, ranges) = ui.finish();
        assert_eq!(layers.len(), ranges.len());
        assert!(layers.len() < 128, "{} layers", layers.len());
    }

    /// Where the window never says which modifiers are held (Android), their keys do: a key
    /// bound with Shift or Ctrl held keeps them, and Ctrl+V is a paste (#634).
    #[test]
    fn modifier_keys_count_where_the_window_does_not_tell_them() {
        use winit::keyboard::{KeyCode as K, ModifiersState as M};
        let mut m = Modifiers::default();
        let mut input = Input::default();
        assert!(!m.key(K::KeyA, true));
        assert!(m.key(K::ShiftLeft, true) && m.key(K::ControlRight, true));
        m.apply(&mut input);
        assert!(input.shift && input.ctrl && !input.alt && m.command());
        // (both Shift keys down, one let go of: still held)
        m.key(K::ShiftRight, true);
        m.key(K::ShiftLeft, false);
        m.key(K::ControlRight, false);
        assert_eq!(m.state(), M::SHIFT);
        // (the keyboard taken away: nothing is held any more)
        m.release_keys();
        assert_eq!(m.state(), M::empty());
        // where the window does tell them, its word holds
        m.key(K::AltLeft, true);
        m.told(M::CONTROL);
        assert_eq!(m.state(), M::CONTROL);
        m.apply(&mut input);
        assert!(!input.shift && input.ctrl && !input.alt);
    }

    /// What was clicked and typed while the launcher drew nothing (a game ran) is gone:
    /// the first frame drawn afterwards pressed the button under the mouse, Start again.
    #[test]
    fn input_while_nothing_is_drawn_is_not_used_afterwards() {
        let mut ui = Ui::new();
        ui.input.pressed = true;
        ui.input.released = true;
        ui.input.right_pressed = true;
        ui.input.double_click = true;
        ui.input.wheel = Vec2::new(0.0, -3.0);
        ui.input.text.push_str("abc");
        ui.input.keys.push(Key::Enter);
        ui.input.raw_key = Some(winit::keyboard::KeyCode::Enter);
        ui.discard_input();
        let i = &ui.input;
        assert!(!i.pressed && !i.released && !i.right_pressed && !i.double_click);
        assert_eq!(i.wheel, Vec2::ZERO);
        assert!(i.text.is_empty() && i.keys.is_empty() && i.raw_key.is_none());
    }

    /// A long dropdown (a bus with hundreds of fleet numbers) scrolls by dragging its bar,
    /// and letting go over an option does not pick it.
    #[test]
    fn a_long_dropdown_scrolls_by_dragging_its_bar() {
        let options: Vec<String> = (0..200).map(|k| format!("{k}")).collect();
        let mut ui = Ui::new();
        let mut sel = 0;
        let field = Rect::new(20.0, 20.0, 240.0, 30.0);
        let frame = |ui: &mut Ui, sel: &mut usize| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 1.0 / 60.0);
            ui.select("n", field, sel, &options);
            ui.finish();
        };
        // open it and let it finish opening
        ui.input.mouse = field.center();
        ui.input.pressed = true;
        ui.input.down = true;
        frame(&mut ui, &mut sel);
        ui.input.down = false;
        ui.input.released = true;
        frame(&mut ui, &mut sel);
        for _ in 0..30 {
            frame(&mut ui, &mut sel);
        }
        let r = popup_rect(ui.popup.as_ref().unwrap(), ui.size);
        assert_eq!(ui.popup.as_ref().unwrap().scroll, 0.0);
        // take the thumb at the top and pull it down to the end of the track
        ui.input.mouse = Vec2::new(r.right() - 4.0, r.y + 5.0);
        ui.input.pressed = true;
        ui.input.down = true;
        frame(&mut ui, &mut sel);
        ui.input.mouse = Vec2::new(r.x + 40.0, r.bottom() + 50.0);
        frame(&mut ui, &mut sel);
        let max = 200.0 * 34.0 - r.h + 8.0;
        assert!(
            (ui.popup.as_ref().unwrap().scroll - max).abs() < 0.5,
            "scrolled to {}",
            ui.popup.as_ref().unwrap().scroll
        );
        // let go over an option: it is not picked, the list stays open
        ui.input.mouse = Vec2::new(r.x + 40.0, r.center().y);
        ui.input.down = false;
        ui.input.released = true;
        frame(&mut ui, &mut sel);
        frame(&mut ui, &mut sel);
        assert_eq!(sel, 0);
        let p = ui.popup.as_ref().expect("the list is still open");
        assert!(p.drag.is_none() && p.picked.is_none());
    }

    /// A finger sliding an open dropdown's list scrolls the list, not the page behind it.
    #[test]
    fn an_open_dropdown_keeps_the_wheel_from_the_page() {
        let options: Vec<String> = (0..50).map(|k| format!("{k}")).collect();
        let mut ui = Ui::new();
        let mut sel = 0;
        let field = Rect::new(20.0, 20.0, 240.0, 30.0);
        ui.input.mouse = field.center();
        for press in [true, false] {
            ui.begin(Vec2::new(400.0, 800.0), 1.0, 1.0 / 60.0);
            (ui.input.pressed, ui.input.released) = (press, !press);
            ui.select("n", field, &mut sel, &options);
            ui.finish();
        }
        let r = popup_rect(ui.popup.as_ref().unwrap(), ui.size);
        ui.begin(Vec2::new(400.0, 800.0), 1.0, 1.0 / 60.0);
        ui.input.mouse = r.center();
        ui.input.wheel.y = -2.0;
        ui.select("n", field, &mut sel, &options);
        assert!(ui.wheel_taken(), "the page would scroll under the list");
        ui.finish();
        assert!(ui.popup.as_ref().unwrap().scroll > 0.0);
        // beside the list the page has it
        ui.begin(Vec2::new(400.0, 800.0), 1.0, 1.0 / 60.0);
        ui.input.mouse = Vec2::new(380.0, 780.0);
        ui.input.wheel.y = -2.0;
        ui.select("n", field, &mut sel, &options);
        assert!(!ui.wheel_taken());
    }

    /// Typing into an open dropdown leaves the options with the text in their name; Enter
    /// takes the first of them, Escape clears the text and then closes the list.
    #[test]
    fn typing_into_a_dropdown_searches_it() {
        let options: Vec<String> = ["Depot", "Bauernhof", "Hauptbahnhof", "Kirche"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut ui = Ui::new();
        let mut sel = 0;
        let field = Rect::new(20.0, 20.0, 240.0, 30.0);
        let frame = |ui: &mut Ui, sel: &mut usize| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 1.0 / 60.0);
            let changed = ui.select("n", field, sel, &options);
            ui.finish();
            changed
        };
        ui.input.mouse = field.center();
        ui.input.pressed = true;
        frame(&mut ui, &mut sel);
        ui.input.released = true;
        frame(&mut ui, &mut sel);
        ui.input.mouse = Vec2::new(700.0, 500.0);
        ui.input.text.push_str("HOF");
        frame(&mut ui, &mut sel);
        assert_eq!(ui.popup.as_ref().unwrap().shown(), vec![1, 2]);
        ui.input.keys.push(Key::Backspace);
        ui.input.text.push_str("f");
        frame(&mut ui, &mut sel);
        ui.input.text.push_str("-x");
        frame(&mut ui, &mut sel);
        assert!(ui.popup.as_ref().unwrap().shown().is_empty());
        ui.input.keys.extend([Key::Backspace, Key::Backspace]);
        frame(&mut ui, &mut sel);
        ui.input.keys.push(Key::Enter);
        assert!(frame(&mut ui, &mut sel), "Enter takes the first match");
        assert_eq!(sel, 1);
        assert!(ui.popup.is_none());
        // Escape: first the text, then the list
        ui.input.mouse = field.center();
        ui.input.pressed = true;
        frame(&mut ui, &mut sel);
        ui.input.released = true;
        frame(&mut ui, &mut sel);
        ui.input.text.push_str("k");
        frame(&mut ui, &mut sel);
        ui.input.keys.push(Key::Escape);
        frame(&mut ui, &mut sel);
        assert!(ui.popup.as_ref().is_some_and(|p| p.query.is_empty()));
        ui.input.keys.push(Key::Escape);
        frame(&mut ui, &mut sel);
        assert!(ui.popup.is_none());
        assert_eq!(sel, 1);
    }

    /// A tween travels from where it stood to its new value in its time, eased (most of the
    /// way early), and stays there; the first time it is at once where it ends. With motion
    /// off every change is at once.
    #[test]
    fn a_tween_travels_eased_and_motion_off_jumps() {
        let mut ui = Ui::new();
        let id = id_of("tween");
        let step = |ui: &mut Ui, to: f32| {
            ui.begin(Vec2::new(100.0, 100.0), 1.0, 0.05);
            ui.tween(id, to, 0.25)
        };
        assert_eq!(step(&mut ui, 0.0), 0.0);
        assert_eq!(step(&mut ui, 10.0), 0.0);
        assert!(ui.moving());
        let v = step(&mut ui, 10.0);
        assert!(v > 4.0 && v < 10.0, "{v}");
        for _ in 0..6 {
            step(&mut ui, 10.0);
        }
        assert_eq!(step(&mut ui, 10.0), 10.0);
        assert!(!ui.moving());
        crate::theme::set_motion(false);
        let jumped = step(&mut ui, 0.0);
        let seen = ui.appear(id_of("appear"), 0.2);
        crate::theme::set_motion(true);
        assert_eq!(jumped, 0.0);
        assert_eq!(seen, 1.0);
    }

    /// What is drawn inside `push_fade` is drawn that much fainter, and what follows
    /// `pop_fade` as before.
    #[test]
    fn a_fade_makes_its_layers_fainter_until_popped() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(100.0, 100.0), 1.0, 0.05);
        ui.push_fade(0.5);
        ui.push_fade(0.5);
        assert_eq!(ui.layers.last().unwrap().0.opacity, 0.25);
        ui.pop_fade();
        assert_eq!(ui.layers.last().unwrap().0.opacity, 0.5);
        ui.pop_fade();
        assert_eq!(ui.layers.last().unwrap().0.opacity, 1.0);
    }

    /// In the launcher every button names itself once the mouse has rested on it about a
    /// second; a tooltip the caller gives after it wins; the game's buttons stay without.
    #[test]
    fn a_launcher_button_names_itself_in_a_tooltip() {
        let r = Rect::new(10.0, 10.0, 80.0, 30.0);
        let rest = |auto: bool, label: &str, own: Option<&str>, secs: f32| {
            let mut ui = Ui::new();
            ui.auto_tips = auto;
            let mut tip = None;
            for _ in 0..(secs / 0.05) as usize {
                ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.05);
                ui.input.mouse = Vec2::new(40.0, 20.0);
                ui.button("b", r, label, None, ButtonKind::Normal);
                if let Some(t) = own {
                    ui.tooltip(r, t);
                }
                tip = ui.tooltip.clone().map(|t| t.0);
            }
            tip
        };
        // (a label the button shows whole is not repeated in a tooltip; a cut one is)
        let long = "Save every folder of the list";
        assert_eq!(rest(true, "Save", None, 1.2), None);
        assert_eq!(rest(true, long, None, 0.5), None);
        assert_eq!(rest(true, long, None, 1.2).as_deref(), Some(long));
        assert_eq!(
            rest(true, "Save", Some("Save the folders"), 1.2).as_deref(),
            Some("Save the folders")
        );
        assert_eq!(rest(false, long, None, 1.2), None);
    }

    /// A tooltip a caller gives waits the same second in the game, where buttons do not name
    /// themselves.
    #[test]
    fn a_tooltip_waits_a_second_in_the_game_too() {
        let r = Rect::new(10.0, 10.0, 36.0, 36.0);
        let rest = |secs: f32| {
            let mut ui = Ui::new();
            let mut tip = None;
            for _ in 0..(secs / 0.05) as usize {
                ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.05);
                ui.input.mouse = Vec2::new(20.0, 20.0);
                ui.tooltip(r, "Close");
                tip = ui.tooltip.clone().map(|t| t.0);
            }
            tip
        };
        assert_eq!(rest(0.1), None);
        assert_eq!(rest(0.5), None);
        assert_eq!(rest(1.2).as_deref(), Some("Close"));
    }

    /// With a text floor (the launcher's), text is measured - and so laid out - no smaller
    /// than that many physical pixels at the frame's scale; larger text and a Ui without one
    /// are as asked.
    #[test]
    fn a_text_floor_keeps_small_text_readable_in_a_small_window() {
        let mut ui = Ui::new();
        let at = |ui: &Ui, px: f32| ui.width("Explore map", px, Weight::Regular);
        ui.begin(Vec2::new(400.0, 300.0), 0.8, 0.05);
        let (small, large) = (at(&ui, 10.0), at(&ui, 15.0));
        assert!(small < large);
        ui.text_floor = 12.0;
        ui.begin(Vec2::new(400.0, 300.0), 0.8, 0.05);
        assert_eq!(at(&ui, 10.0), large);
        assert_eq!(
            at(&ui, 18.0),
            ui.fonts.width("Explore map", 18.0, Weight::Regular)
        );
        ui.begin(Vec2::new(400.0, 300.0), 2.0, 0.05);
        assert_eq!(at(&ui, 10.0), small);
    }
}
