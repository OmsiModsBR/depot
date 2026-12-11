//! The game's menus are drawn without multisampling: with soft edges on, round shapes end
//! in a one-pixel band that fades out (their curves are not stepped), and plain boxes keep
//! their hard, straight edges. Off (the launcher's multisampled window), nothing is added.

use glam::Vec2;
use omsi_ui::theme::set_soft_edges;
use omsi_ui::{Color, Painter, Rect};

/// How many of the vertices drawn are fully transparent (the outer side of a soft edge),
/// and how far the farthest one lies from `centre`.
fn faded(p: &Painter, centre: Vec2) -> (usize, f32) {
    let out: Vec<_> = p.verts.iter().filter(|v| v.color[3] == 0.0).collect();
    let far = p
        .verts
        .iter()
        .map(|v| Vec2::new(v.pos[0], v.pos[1]).distance(centre))
        .fold(0.0, f32::max);
    (out.len(), far)
}

/// (one test: soft edges are a switch of the whole process, and tests run side by side)
#[test]
fn round_shapes_get_a_soft_edge_only_when_asked() {
    let c = Color::WHITE;
    let centre = Vec2::new(50.0, 50.0);
    for on in [false, true] {
        set_soft_edges(on);
        let mut p = Painter::with_scale(2.0);
        p.circle(centre, 10.0, c);
        let (n, far) = faded(&p, centre);
        assert_eq!(n > 0, on, "circle, soft edges {on}");
        // (one pixel at a scale of 2: half a point outside the circle)
        let edge = if on { 10.5 } else { 10.0 };
        assert!((far - edge).abs() < 0.01, "{far} for {edge}");

        let mut p = Painter::with_scale(2.0);
        p.rounded(Rect::new(10.0, 10.0, 80.0, 30.0), 8.0, c);
        assert_eq!(faded(&p, centre).0 > 0, on, "rounded box, soft edges {on}");

        // (a plain box keeps its hard, straight edges either way)
        let mut p = Painter::with_scale(1.0);
        p.rounded(Rect::new(10.0, 10.0, 80.0, 30.0), 0.0, c);
        assert_eq!(faded(&p, centre).0, 0, "plain box, soft edges {on}");
    }
    set_soft_edges(false);
}
