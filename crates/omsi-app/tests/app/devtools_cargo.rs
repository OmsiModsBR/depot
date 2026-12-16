//! Developer mode: the Cargo page puts weights in the player's vehicle (every passenger place,
//! a chosen place, a free spot inside the cabin) and they count in the sections as people do.

use glam::{Vec2, Vec3};
use omsi_ui::widgets::{id_of, Ui};
use openomsi_game::testing::devtools::{
    CargoState, DevEvent, DevFrame, DevTools, Plan, SimCargo, Tab, CARGO_KG_DEFAULT, CARGO_KG_MOST,
};

const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

/// An articulated bus's cabin: a front section with 8 seats and 4 standing places, a joint
/// at y = -2, a rear section with 6 seats.
pub fn articulated() -> Plan {
    let mut places = Vec::new();
    for k in 0..4 {
        let y = 5.0 - k as f32 * 1.2;
        places.push((Vec3::new(-0.9, y, 0.55), true));
        places.push((Vec3::new(-0.9, y - 0.5, 0.55), true));
        places.push((Vec3::new(0.9, y, 0.55), true));
        places.push((Vec3::new(0.9, y - 0.5, 0.55), true));
    }
    for k in 0..3 {
        places.push((Vec3::new(0.0, 1.0 - k as f32 * 0.6, 0.0), false));
    }
    for k in 0..6 {
        places.push((
            Vec3::new(
                if k % 2 == 0 { -0.9 } else { 0.9 },
                -3.0 - (k / 2) as f32 * 1.4,
                0.55,
            ),
            true,
        ));
    }
    let path = [
        Vec3::new(0.0, 6.0, 0.0),
        Vec3::new(0.0, -2.0, 0.0),
        Vec3::new(0.0, -8.0, 0.0),
    ];
    // (a person's centre as the game would give it: 0.96 m over a standing place's point,
    // 0.22 m over a seat's)
    let places = places.into_iter().map(|(pos, seated): (Vec3, bool)| {
        (
            pos,
            pos + Vec3::Z * if seated { 0.22 } else { 0.96 },
            seated,
        )
    });
    Plan::of(places, path, vec![-2.0], 0.96)
}

fn loaded(depot: bool) -> SimCargo {
    let mut l = SimCargo::default();
    l.vehicle_is(Some(1), || Some(articulated()), depot);
    l
}

#[test]
fn every_place_takes_the_weight_in_the_field() {
    let mut l = loaded(true);
    assert_eq!(l.state, CargoState::Active);
    assert!(l.fill_all());
    assert_eq!(l.marks().len(), l.plan().seats.len());
    assert_eq!(l.total_kg(), CARGO_KG_DEFAULT * l.marks().len() as f32);
    // (a seat's weight is centred above its point, as a person sits)
    let seat = l.plan().seats[0];
    assert!(seat.at.z > 0.55);
    // a second fill with another weight changes the weights, adds no marks
    let n = l.marks().len();
    assert!(l.set_kg(100.0));
    assert!(l.fill_all());
    assert_eq!(l.marks().len(), n);
    assert_eq!(l.total_kg(), 100.0 * n as f32);
}

#[test]
fn the_sections_are_weighed_as_the_people_are() {
    let mut l = loaded(true);
    l.fill_all();
    // 19 places in front of the joint, 6 behind it
    assert_eq!(l.sections_kg(), vec![19.0 * 80.0, 6.0 * 80.0]);
    // a free weight behind the joint weighs on the rear section
    assert!(l.put_free(Vec2::new(0.0, -7.0)));
    assert_eq!(l.sections_kg(), vec![19.0 * 80.0, 7.0 * 80.0]);
}

#[test]
fn a_click_on_a_place_weighs_it_and_on_a_loaded_one_chooses_it() {
    let mut l = loaded(true);
    assert!(l.click_seat(3));
    assert_eq!(l.marks().len(), 1);
    assert_eq!(l.marks()[0].seat, Some(3));
    let id = l.selected.unwrap();
    // (the weight of the field is the chosen one's)
    assert!(l.set_kg(95.0));
    assert_eq!(l.marks()[0].kg, 95.0);
    assert!(l.click_seat(5));
    assert_eq!(l.marks().len(), 2);
    assert_eq!(l.marks()[1].kg, 95.0);
    // a click on the first again chooses it and shows its weight
    assert!(l.set_kg(60.0));
    assert!(l.click_seat(3));
    assert_eq!(l.selected, Some(id));
    assert_eq!(l.kg, 95.0);
    assert!(l.remove_selected());
    assert_eq!(l.marks().len(), 1);
}

#[test]
fn a_free_weight_stays_inside_the_cabin() {
    let mut l = loaded(true);
    assert!(!l.put_free(Vec2::new(0.0, 40.0)));
    assert!(!l.put_free(Vec2::new(f32::NAN, 0.0)));
    assert!(l.put_free(Vec2::new(0.2, 3.3)));
    let id = l.selected.unwrap();
    // dragged out of the box it is put back at the box's edge
    assert!(l.move_to(id, Vec2::new(30.0, -30.0)));
    let m = l.marks()[0];
    assert!(m.at.x <= l.plan().max.x && m.at.y >= l.plan().min.y);
    // a mark on a place does not leave it
    assert!(l.click_seat(0));
    let seat_mark = l.selected.unwrap();
    assert!(!l.move_to(seat_mark, Vec2::new(0.0, 0.0)));
}

#[test]
fn no_weight_is_no_number_and_a_big_one_is_cut() {
    let mut l = loaded(true);
    assert!(!l.set_kg(f32::NAN));
    assert!(!l.set_kg(0.0));
    assert!(!l.set_kg(-4.0));
    assert_eq!(l.kg, CARGO_KG_DEFAULT);
    assert!(l.set_kg(1.0e9));
    assert_eq!(l.kg, CARGO_KG_MOST);
}

#[test]
fn the_weights_go_with_the_vehicle() {
    let mut l = loaded(true);
    l.fill_all();
    assert!(l.take_changed());
    // the same vehicle: kept, and nothing to take
    l.vehicle_is(Some(1), || unreachable!(), true);
    assert!(!l.take_changed());
    assert_eq!(l.points().len(), l.plan().seats.len());
    // another vehicle: none of them
    assert!(l.vehicle_is(Some(2), || Some(articulated()), true));
    assert!(l.marks().is_empty() && l.points().is_empty());
}

#[test]
fn on_classic_physics_nothing_is_put_and_nothing_weighs() {
    let mut l = loaded(false);
    assert_eq!(l.state, CargoState::NotDepot);
    assert!(!l.fill_all() && !l.click_seat(0) && !l.put_free(Vec2::new(0.0, 0.0)));
    assert!(l.points().is_empty());
    // no cabin: the same
    let mut none = SimCargo::default();
    none.vehicle_is(None, || None, true);
    assert_eq!(none.state, CargoState::NoCabin);
}

fn page(l: SimCargo) -> DevTools {
    let mut t = DevTools::for_run(true).unwrap();
    t.cargo = l;
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Cargo.index()));
    t
}

/// Draw `frame` with the mouse at `at` pressed, then released; what the click asked, and
/// the rectangle drawn for `id` (when there is one).
fn click_at(frame: &DevFrame, at: Vec2) -> Vec<DevEvent> {
    let mut ui = Ui::new();
    // (a first picture, so that the page is drawn once before the mouse is on it)
    ui.begin(SIZE, 1.0, 0.016);
    frame.draw(&mut ui, SIZE);
    ui.finish();
    ui.input.pressed = true;
    ui.input.down = true;
    ui.begin(SIZE, 1.0, 0.016);
    ui.input.mouse = at;
    let mut events = frame.draw(&mut ui, SIZE);
    ui.finish();
    ui.input.pressed = false;
    ui.input.released = true;
    ui.input.down = false;
    ui.begin(SIZE, 1.0, 0.016);
    ui.input.mouse = at;
    events.extend(frame.draw(&mut ui, SIZE));
    ui.finish();
    events
}

fn rect_of(frame: &DevFrame, name: &str) -> omsi_ui::Rect {
    let mut ui = Ui::new();
    ui.begin(SIZE, 1.0, 0.016);
    frame.draw(&mut ui, SIZE);
    ui.finish();
    *ui.drawn
        .get(&id_of(name))
        .unwrap_or_else(|| panic!("{name} was not drawn"))
}

#[test]
fn the_page_has_a_button_for_every_place_and_the_buttons_ask_for_it() {
    let t = page(loaded(true));
    let frame = t.frame(0.0);
    let all = rect_of(&frame, "dev-cargo-all").center();
    assert_eq!(click_at(&frame, all), [DevEvent::CargoFill]);
    let plus = rect_of(&frame, "dev-cargo-plus").center();
    assert_eq!(click_at(&frame, plus), [DevEvent::CargoStep(1)]);
    let preset = rect_of(&frame, "dev-cargo-100").center();
    assert_eq!(click_at(&frame, preset), [DevEvent::CargoKg(100)]);
    // a place of the plan and the empty floor
    let seat = rect_of(&frame, "dev-cargo-floor");
    let events = click_at(&frame, seat.center());
    assert!(
        matches!(
            events.as_slice(),
            [DevEvent::CargoPut(..)] | [DevEvent::CargoSeat(_)]
        ),
        "{events:?}"
    );
}

#[test]
fn the_events_change_the_weights_and_the_run_is_marked_changed() {
    let mut t = page(loaded(true));
    assert_eq!(t.applied, 0);
    // (the weight of the field alone changes nothing in the vehicle)
    t.apply(DevEvent::CargoKg(100));
    t.apply(DevEvent::CargoKg(80));
    assert_eq!(t.applied, 0);
    t.apply(DevEvent::CargoFill);
    // (counted and written once the frame takes the weights)
    assert_eq!(t.applied, 0);
    assert!(t.cargo_settled().is_some());
    assert_eq!(t.applied, 1);
    assert_eq!(t.cargo.marks().len(), t.cargo.plan().seats.len());
    t.apply(DevEvent::CargoKg(100));
    t.apply(DevEvent::CargoStep(-2));
    assert_eq!(t.cargo.kg, 80.0);
    t.apply(DevEvent::CargoPut(20, 330));
    assert_eq!(t.cargo.marks().last().unwrap().seat, None);
    t.apply(DevEvent::CargoRemove);
    t.apply(DevEvent::CargoClear);
    assert!(t.cargo.marks().is_empty());
    // typing the weight
    t.apply(DevEvent::EditCargoKg);
    t.edit.as_mut().unwrap().text = "120".into();
    t.commit_edit();
    assert_eq!(t.cargo.kg, 120.0);
    assert!(
        t.pending.is_empty(),
        "the weight is no command of the protocol"
    );
}

#[test]
fn a_change_of_the_weights_is_one_command_with_the_weights_it_leaves() {
    use omsi_devtools_proto::Command;
    let mut t = page(loaded(true));
    assert_eq!(t.cargo_settled(), None, "nothing changed yet");
    t.apply(DevEvent::CargoKg(120));
    t.apply(DevEvent::CargoPut(20, 330));
    let Some(Command::SetCargo { weights }) = t.cargo_settled() else {
        panic!("a weight was put: it is a command");
    };
    assert_eq!(weights.len(), 1);
    assert_eq!(
        (weights[0][0], weights[0][1], weights[0][3]),
        (0.2, 3.3, 120.0)
    );
    assert_eq!(t.applied, 1);
    assert_eq!(t.cargo_settled(), None, "written once");
    // every weight gone is a command too, with none left
    t.apply(DevEvent::CargoClear);
    assert_eq!(
        t.cargo_settled(),
        Some(Command::SetCargo { weights: vec![] })
    );
    assert_eq!(t.applied, 2);
}

#[test]
fn a_drag_is_one_command_when_the_weight_is_let_go() {
    use omsi_devtools_proto::Command;
    let mut t = page(loaded(true));
    t.apply(DevEvent::CargoPut(20, 330));
    assert!(t.cargo_settled().is_some());
    let id = t.cargo.selected.unwrap();
    // a hundred frames of dragging: the weight follows, the count stands
    for _ in 0..100 {
        t.apply(DevEvent::CargoHold);
        t.apply(DevEvent::CargoMove(id, 2, -5));
        assert_eq!(t.cargo_settled(), None, "held: not yet a command");
    }
    assert_eq!(t.applied, 1);
    let at = t.cargo.marks()[0].at;
    assert!(
        (at.x - 0.4).abs() < 1e-4 && (at.y - 2.8).abs() < 1e-4,
        "{at:?}"
    );
    // let go: one command, with the weight where it was left
    let Some(Command::SetCargo { weights }) = t.cargo_settled() else {
        panic!("the drag ended: one command");
    };
    assert!((weights[0][0] - 0.4).abs() < 1e-4);
    assert_eq!(t.applied, 2);
    // a press that moves nothing changes nothing
    t.apply(DevEvent::CargoHold);
    assert_eq!(t.cargo_settled(), None);
    assert_eq!(t.cargo_settled(), None);
    assert_eq!(t.applied, 2);
}

#[test]
fn a_click_on_a_weight_s_flag_chooses_it_and_leaves_it_where_it_is() {
    let mut t = page(loaded(true));
    t.apply(DevEvent::CargoPut(20, 330));
    t.apply(DevEvent::CargoPut(-30, 100));
    let first = t.cargo.marks()[0].id;
    let frame = t.frame(0.0);
    let floor = rect_of(&frame, "dev-cargo-floor");
    // (the first weight's flag: found by clicking near where the plan draws it)
    let plan = t.cargo.plan().clone();
    let (len, wid) = (plan.max.y - plan.min.y, plan.max.x - plan.min.x);
    let scale = (floor.w / len).min(floor.h / wid);
    let at = Vec2::new(
        floor.x + (3.3 - plan.min.y) * scale + 5.0,
        floor.y + (0.2 - plan.min.x) * scale - 9.0,
    );
    let events = click_at(&frame, at);
    assert_eq!(
        events,
        [DevEvent::CargoSelect(first), DevEvent::CargoHold],
        "pressed off the flag's foot, and still no move"
    );
}

#[test]
fn a_game_with_no_weights_has_nothing_to_draw_of_them() {
    let t = DevTools::for_run(true).unwrap();
    assert!(t.frame(0.0).flags.is_empty());
    let mut t = t;
    t.apply(DevEvent::TogglePanel);
    // (the page's frame is made only while the page is shown)
    assert!(t.frame(0.0).panel.unwrap().cargo.is_none());
}

/// The page and the flags over a picture, to look at: `DEPOT_DEV_PNG=<dir> cargo test ...
/// the_cargo_page_draws_over_the_picture -- --ignored` writes them (needs a graphics
/// adapter, a software one will do).
#[test]
#[ignore]
fn the_cargo_page_draws_over_the_picture() {
    use openomsi_game::testing::devtools::WorldFlag;
    use openomsi_game::testing::ui::overlay::NewUi;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let options = omsi_render::RenderOptions {
        msaa: 1,
        ssao: false,
        shadow_size: 1024,
        fxaa: false,
        render_scale: 1.0,
        ..Default::default()
    };
    let Ok(mut r) = pollster::block_on(omsi_render::Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        options,
    )) else {
        eprintln!("no graphics adapter: skipped");
        return;
    };
    let mut scene = r.new_scene();
    let camera = omsi_render::Camera {
        position: glam::DVec3::new(0.0, 0.0, 2.0),
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 2000.0,
    };
    let lighting = omsi_render::Lighting {
        shadows: false,
        ..Default::default()
    };
    let size = (1600u32, 900u32);
    let out = std::env::var("DEPOT_DEV_PNG").ok();
    let mut ui = NewUi::default();
    ui.install(&mut r, None);
    let away = Vec2::new(-100.0, -100.0);
    let mut shoot = |name: &str, dev: DevFrame| {
        ui.set(None, None, None, None, None, away, None, Some(dev));
        let mut img = Vec::new();
        for _ in 0..3 {
            img = r
                .render_to_image(&mut scene, size.0, size.1, &camera, &lighting)
                .unwrap();
        }
        if let Some(dir) = out.as_ref() {
            std::fs::create_dir_all(dir).unwrap();
            image::save_buffer(
                format!("{dir}/{name}.png"),
                &img,
                size.0,
                size.1,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
    };
    // all the places
    let mut t = page(loaded(true));
    t.apply(DevEvent::CargoFill);
    shoot("carga-1-todos-os-lugares", t.frame(0.0));
    // a crowd at the back, one free weight chosen
    t.apply(DevEvent::CargoClear);
    for seat in 16..25 {
        t.apply(DevEvent::CargoSeat(seat));
    }
    t.apply(DevEvent::CargoKg(120));
    t.apply(DevEvent::CargoPut(-20, 410));
    let mut frame = t.frame(0.0);
    frame.flags = vec![
        WorldFlag {
            at: Vec2::new(520.0, 420.0),
            kg: 80.0,
            chosen: false,
            named: true,
        },
        WorldFlag {
            at: Vec2::new(430.0, 470.0),
            kg: 80.0,
            chosen: false,
            named: true,
        },
        WorldFlag {
            at: Vec2::new(380.0, 520.0),
            kg: 120.0,
            chosen: true,
            named: true,
        },
        WorldFlag {
            at: Vec2::new(300.0, 480.0),
            kg: 80.0,
            chosen: false,
            named: false,
        },
    ];
    shoot("carga-2-mistura-e-bandeiras", frame);
    // OMSI Classic
    let t = page(loaded(false));
    shoot("carga-3-classic", t.frame(0.0));
    // typing the weight
    let mut t = page(loaded(true));
    t.apply(DevEvent::EditCargoKg);
    t.edit.as_mut().unwrap().text = "1200".into();
    shoot("carga-4-digitando", t.frame(0.0));
}

#[test]
fn the_points_the_game_takes_are_weighed_by_the_peoples_own_rule() {
    // (the same function weighs the people aboard: a weight is a mass at a place)
    let mut l = loaded(true);
    l.click_seat(0);
    l.put_free(Vec2::new(0.0, -7.0));
    let sections = [(l.plan().joints[0], Vec3::new(0.0, -2.2, 0.0))];
    let by = omsi_sim::people::payload_by_section(
        &sections,
        l.points().into_iter().map(|(at, kg)| (at, kg / 1000.0)),
    );
    assert_eq!(by.len(), 2);
    assert_eq!(by[0].kg, 80.0);
    assert_eq!(by[1].kg, 80.0);
    // the rear section's mass is centred 4.8 m behind its own origin
    assert!(
        (by[1].centre.y - (-7.0 + 2.2)).abs() < 1e-3,
        "{:?}",
        by[1].centre
    );
}

/// The people take the tools' weights in kg and weigh them as they weigh a person; people
/// that were told none yet (a game session made anew) say so, whatever the weights are.
#[test]
fn the_people_are_told_the_weights_once_and_weigh_them_in_kg() {
    use openomsi_game::testing::humans::Humans;
    let mut h = Humans::new(std::path::Path::new("/nonexistent"));
    assert!(!h.sim_cargo_told());
    assert_eq!(h.player_payload()[0].kg, 0.0);
    // (no weight is told too: the people know there is none)
    h.set_sim_cargo(&[]);
    assert!(h.sim_cargo_told());
    h.set_sim_cargo(&[
        (Vec3::new(0.0, 1.0, 1.0), 80.0),
        (Vec3::new(0.0, 3.0, 1.0), 120.0),
    ]);
    let all = h.player_payload();
    assert!((all[0].kg - 200.0).abs() < 1e-3, "{}", all[0].kg);
    assert!((all[0].centre.y - 2.2).abs() < 1e-4);
}
