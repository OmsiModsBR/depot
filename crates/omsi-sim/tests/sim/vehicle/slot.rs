//! A value in a slot another can take the place of: a type's definition, which the developer
//! mode's file values replace, and its compiled scripts, which its script reload replaces.

use omsi_sim::{DefSlot, ProgramSlot, Slot};
use omsi_vehicle::Vehicle;
use std::sync::Arc;

fn of_mass(mass: f32) -> Vehicle {
    Vehicle {
        mass,
        ..Default::default()
    }
}

/// The slot reads as the value put in it last; a reference taken before stays good.
#[test]
fn a_replaced_definition_is_read_and_an_old_reference_stays_good() {
    let slot = DefSlot::new(of_mass(10.0));
    assert_eq!(slot.replaced(), 0);
    let before: &Vehicle = &slot;
    slot.replace(of_mass(12.0));
    assert_eq!(before.mass, 10.0);
    assert_eq!(slot.mass, 12.0);
    slot.replace(of_mass(14.0));
    assert_eq!(slot.mass, 14.0);
    assert_eq!(slot.replaced(), 2);
}

/// A change in place (by whoever holds the type alone) reaches the value in use.
#[test]
fn a_change_in_place_reaches_the_definition_in_use() {
    let mut slot = DefSlot::new(Vehicle::default());
    slot.mass = 2.0;
    assert_eq!(slot.mass, 2.0);
    slot.replace(of_mass(3.0));
    slot.mass = 5.0;
    assert_eq!(slot.mass, 5.0);
    assert_eq!(slot.replaced(), 1);
}

/// There is no bound: every replacement is read in turn across the slot's growing blocks
/// (1, 2, 4, ... values), and each value it held before is still there, where a reference to
/// it was taken.
#[test]
fn every_replacement_is_read_and_each_earlier_value_stays() {
    let slot: Slot<usize> = Slot::new(0);
    let mut seen: Vec<&usize> = vec![&slot];
    for i in 1..=5000 {
        slot.replace(i);
        assert_eq!(*slot, i);
        seen.push(&*slot);
    }
    assert_eq!(slot.replaced(), 5000);
    assert!(seen.iter().enumerate().all(|(i, v)| **v == i));
}

/// Replacements from several threads at once all land: none is lost.
#[test]
fn replacements_at_once_all_land() {
    let slot: Slot<u64> = Slot::new(0);
    std::thread::scope(|s| {
        for t in 0..8u64 {
            let slot = &slot;
            s.spawn(move || {
                for i in 0..500 {
                    slot.replace(t * 1000 + i);
                }
            });
        }
    });
    assert_eq!(slot.replaced(), 4000);
}

/// The scripts' slot reads as its program, shares it as before (`clone` is the program in
/// use, not a copy), and changes it in place for whoever holds the type alone.
#[test]
fn the_scripts_slot_shares_and_changes_its_program() {
    let mut slot: ProgramSlot = omsi_script::Program::default().into();
    let first = slot.clone();
    let mut next = omsi_script::Program::default();
    next.var_names.push("a".into());
    slot.replace(Arc::new(next));
    assert!(first.var_names.is_empty());
    assert_eq!(slot.var_names, vec!["a".to_string()]);
    assert!(Arc::ptr_eq(&slot.clone(), &slot.clone()));
    slot.make_mut().var_names.push("b".into());
    assert_eq!(slot.var_names.len(), 2);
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
    for i in 0..1000 {
        used.replace(of_mass(i as f32));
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
    time("slot replaced 1000 times", &|| {
        std::hint::black_box(&used).mass
    });
}
