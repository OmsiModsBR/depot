use glam::Vec3;
use openomsi_game::testing::money::*;
use std::path::PathBuf;

#[test]
fn coins_lie_flat_on_the_point_not_stacked() {
    let point = Vec3::new(0.4, 5.0, 1.1);
    let mut rng = Money::with_currency(None, PathBuf::new());
    rng.rng = 7;
    let mut top = f32::MIN;
    for _ in 0..80 {
        let r = [rng.rand_f(), rng.rand_f(), rng.rand_f()];
        let m = Money::coin_place(point, [0.1, 0.06], r);
        let p = m.transform_point3(Vec3::ZERO);
        assert!((p.x - point.x).abs() <= 0.05 + 1e-6 && (p.y - point.y).abs() <= 0.03 + 1e-6);
        top = top.max(p.z);
    }
    // 80 coins: all at the point's height (they were 80 * 3 mm = 24 cm high before)
    assert!((top - point.z).abs() < 1e-6, "{top}");
}

#[test]
fn leaving_the_bus_takes_payment_and_change_off_the_desk() {
    let mut m = Money::with_currency(None, PathBuf::new());
    // two coins paid, one handed out as change
    m.placed = vec![
        item(10, 0, DeskKind::Payment, None),
        item(11, 1, DeskKind::Payment, None),
        item(12, 2, DeskKind::Change, Some("tray")),
    ];
    m.clear_all();
    // nothing left to draw in the next bus's frame; all three are hidden on the next sync
    assert!(m.placed.is_empty());
    let mut hidden = m.hidden.clone();
    hidden.sort();
    assert_eq!(hidden, vec![10, 11, 12]);
    assert_eq!(m.change_value(), 0.0);
}

fn item(instance: usize, piece: usize, kind: DeskKind, parent: Option<&str>) -> DeskItem {
    DeskItem::new(
        instance,
        glam::Mat4::IDENTITY,
        piece,
        kind,
        parent.map(str::to_string),
    )
}

#[test]
fn a_torn_ticket_lies_until_the_passenger_takes_it_with_the_money() {
    let mut m = Money::with_currency(None, PathBuf::new());
    m.placed = vec![
        item(10, 0, DeskKind::Payment, None),
        item(11, 3, DeskKind::Ticket, None),
        item(12, 2, DeskKind::Change, None),
    ];
    m.torn.push(1);
    // the last torn off is the one handed over, even before it is drawn
    assert_eq!(m.lying_ticket(), Some(1));
    // the passenger takes the ticket: the money and every ticket leave the desk, the change
    // stays for the passenger to take
    m.clear(false);
    assert_eq!(m.lying_ticket(), None);
    assert_eq!(m.placed.len(), 1);
    assert_eq!(m.placed[0].kind, DeskKind::Change);
    assert_eq!(m.hidden, vec![10, 11]);
}

#[test]
fn a_piece_clicked_leaves_the_desk() {
    let mut m = Money::with_currency(None, PathBuf::new());
    m.placed = vec![
        item(10, 4, DeskKind::Ticket, None),
        item(11, 0, DeskKind::Change, None),
        item(12, 2, DeskKind::Ticket, None),
    ];
    assert_eq!(m.change_count(), 1);
    // a change coin back into the changer
    let back = m.take(1).unwrap();
    assert_eq!((back.instance, back.kind), (11, DeskKind::Change));
    assert_eq!(m.change_count(), 0);
    // the last ticket taken back: the one before is the ticket handed over now
    assert_eq!(m.lying_ticket(), Some(2));
    m.take(1);
    assert_eq!(m.lying_ticket(), Some(4));
    assert_eq!(m.hidden, vec![11, 12]);
    assert!(m.take(5).is_none());
}
