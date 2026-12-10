//! A type's definition in a slot the developer mode's file values can replace.

use omsi_sim::{DefSlot, DEF_REPLACEMENTS_MOST};
use omsi_vehicle::Vehicle;

fn of_mass(mass: f32) -> Vehicle {
    Vehicle {
        mass,
        ..Default::default()
    }
}

/// The slot reads as the definition put in it last; a reference taken before stays good.
#[test]
fn a_replaced_definition_is_read_and_an_old_reference_stays_good() {
    let slot = DefSlot::new(of_mass(10.0));
    assert_eq!(slot.replaced(), 0);
    let before: &Vehicle = &slot;
    slot.replace(of_mass(12.0)).unwrap();
    assert_eq!(before.mass, 10.0);
    assert_eq!(slot.mass, 12.0);
    slot.replace(of_mass(14.0)).unwrap();
    assert_eq!(slot.mass, 14.0);
    assert_eq!(slot.replaced(), 2);
}

/// A change in place (by whoever holds the type alone) reaches the definition in use.
#[test]
fn a_change_in_place_reaches_the_definition_in_use() {
    let mut slot = DefSlot::new(Vehicle::default());
    slot.mass = 2.0;
    assert_eq!(slot.mass, 2.0);
    slot.replace(of_mass(3.0)).unwrap();
    slot.mass = 5.0;
    assert_eq!(slot.mass, 5.0);
}

/// The history is bounded: past the most replacements the slot refuses, hands the
/// definition back and keeps the one in use.
#[test]
fn the_replacements_are_bounded() {
    let slot = DefSlot::new(of_mass(1.0));
    for i in 0..DEF_REPLACEMENTS_MOST {
        slot.replace(of_mass(i as f32 + 2.0)).unwrap();
    }
    let last = slot.mass;
    let back = slot.replace(of_mass(-1.0)).unwrap_err();
    assert_eq!(back.mass, -1.0);
    assert_eq!(slot.mass, last);
    assert_eq!(slot.replaced(), DEF_REPLACEMENTS_MOST);
}

/// What a read costs, a slot never replaced against one replaced many times, and against
/// a plain field (run by hand: `--ignored --nocapture`, in release).
#[test]
#[ignore]
fn what_a_read_costs() {
    const READS: usize = 50_000_000;
    let plain = std::hint::black_box(of_mass(1.0));
    let fresh = std::hint::black_box(DefSlot::new(of_mass(1.0)));
    let used = DefSlot::new(of_mass(1.0));
    for i in 0..DEF_REPLACEMENTS_MOST {
        used.replace(of_mass(i as f32)).unwrap();
    }
    let used = std::hint::black_box(used);
    let time = |name: &str, read: &dyn Fn() -> f32| {
        let t = std::time::Instant::now();
        let mut sum = 0.0f32;
        for _ in 0..READS {
            sum += std::hint::black_box(read());
        }
        let ns = t.elapsed().as_secs_f64() * 1e9 / READS as f64;
        println!("{name}: {ns:.2} ns a read ({sum})");
    };
    time("plain field", &|| std::hint::black_box(&plain).mass);
    time("slot never replaced", &|| std::hint::black_box(&fresh).mass);
    time("slot replaced 512 times", &|| std::hint::black_box(&used).mass);
}
