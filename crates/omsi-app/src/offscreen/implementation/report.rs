//! What the offscreen run logs about the session when it ends: the traffic and the people.

use crate::gameplay::humans::Humans;
use crate::gameplay::player::Player;
use crate::gameplay::traffic::Traffic;
use crate::world::scene::World;
use omsi_render::{Camera, Renderer, Scene};

/// The passengers when the run ends: how many and in what state, the money, the people near
/// the player, the player's doors and stop request, and (`OMSI_DEBUG_HUMANS`) each person
/// and the stops.
pub(crate) fn people(
    humans: Option<Humans>,
    world: &World,
    renderer: &Renderer,
    scene: &mut Scene,
    player_ref: Option<&Player>,
    camera: &Camera,
) {
    if let Some(mut h) = humans {
        let center = player_ref
            .map(|p| p.vehicle.position)
            .unwrap_or(camera.position);
        if let Some(p) = player_ref {
            h.sync_money(world, renderer, scene, &p.vehicle);
        }
        h.sync(renderer, scene, center);
        log::info!(
            "passengers: {} people ({}), request {:?}, paid {:?}, change due {:?}",
            h.people.len(),
            h.summary(),
            h.request,
            h.paid,
            h.change_due
        );
        if omsi_cfg::flags::DEBUG_HUMANS.is_set() {
            let centre = player_ref
                .map(|p| p.vehicle.position)
                .unwrap_or(camera.position);
            for (k, p) in h
                .positions()
                .into_iter()
                .filter(|(_, p)| (*p - centre).length() < 40.0)
            {
                log::info!("  {k} at ({:.1}, {:.1}, {:.1})", p.x, p.y, p.z);
            }
        }
        if omsi_cfg::flags::DEBUG_HUMANS.is_set() {
            for p in &h.people {
                log::info!(
                    "  {:?} at ({:.1}, {:.1}, {:.1})",
                    p.state_name(),
                    p.position().x,
                    p.position().y,
                    p.position().z
                );
            }
        }
        if let Some(p) = player_ref {
            log::info!(
                "player doors {:?} PAX_Entry_Open {:?} PAX_Entry_Req {:?} PAX_Exit_Open {:?} PAX_Exit_Req {:?} haltewunsch {:?} speed {:.1}",
                (0..4).map(|i| p.vehicle.var(&format!("door_{i}")).unwrap_or(0.0)).collect::<Vec<_>>(),
                (0..2).map(|i| p.vehicle.var(&format!("PAX_Entry{i}_Open")).unwrap_or(0.0)).collect::<Vec<_>>(),
                (0..2).map(|i| p.vehicle.var(&format!("PAX_Entry{i}_Req")).unwrap_or(0.0)).collect::<Vec<_>>(),
                (0..2).map(|i| p.vehicle.var(&format!("PAX_Exit{i}_Open")).unwrap_or(0.0)).collect::<Vec<_>>(),
                (0..2).map(|i| p.vehicle.var(&format!("PAX_Exit{i}_Req")).unwrap_or(0.0)).collect::<Vec<_>>(),
                p.vehicle.var("haltewunsch"),
                p.vehicle.motion().velocity_kmh()
            );
            if omsi_cfg::flags::DEBUG_HUMANS.is_set() {
                for (id, pos, rot, name) in world.bus_stops.lock().iter() {
                    log::info!(
                        "  bus stop {id} '{name}' at ({:.1}, {:.1}) heading {rot:.0}",
                        pos.x,
                        pos.y
                    );
                }
            }
            if let Some((id, pos, _, name)) = world.bus_stops.lock().iter().min_by(|a, b| {
                (a.1 - p.vehicle.position)
                    .length()
                    .total_cmp(&(b.1 - p.vehicle.position).length())
            }) {
                log::info!(
                    "nearest bus stop {id} '{name}' at ({:.1}, {:.1}) is {:.1} m away",
                    pos.x,
                    pos.y,
                    (*pos - p.vehicle.position).length()
                );
            }
        }
    }
}

/// The traffic when the run ends: the vehicles, the buses, the car nearest the player, the
/// stuck and overlapping cars, the mean speed, the scheduled buses and where each car is on
/// its route.
pub(crate) fn traffic(
    traffic: Option<&mut Traffic>,
    world: &World,
    renderer: &Renderer,
    scene: &mut Scene,
    player_ref: Option<&Player>,
) {
    if let Some(t) = traffic {
        t.sync(world, renderer, scene);
        let buses = t
            .cars
            .iter()
            .filter(|c| c.vehicle.ty.def.passenger_cabin.is_some())
            .count();
        // a car that is stopped where nothing is holding it, or one sitting inside another,
        // is a traffic bug: report both so they can be counted rather than guessed at
        let stuck = t.cars.iter().filter(|c| c.stopped > 60.0).count();
        let mut overlapping = 0;
        for (i, a) in t.cars.iter().enumerate() {
            for b in t.cars.iter().skip(i + 1) {
                if (a.vehicle.position - b.vehicle.position).length() < 2.5 {
                    overlapping += 1;
                }
            }
        }
        if let Some(p) = player_ref {
            let near = t
                .cars
                .iter()
                .map(|c| (c.vehicle.position - p.vehicle.position).length())
                .fold(f64::MAX, f64::min);
            if near < 40.0 {
                log::info!("nearest AI vehicle to the player: {near:.1} m");
            }
        }
        if omsi_cfg::flags::DEBUG_STUCK.is_set() {
            for l in t.stuck_report() {
                log::info!("stuck: {l}");
            }
        }
        if stuck > 0 || overlapping > 0 {
            log::info!(
                "traffic health: {stuck} stuck for over a minute, {overlapping} pairs overlapping"
            );
            if omsi_cfg::flags::DEBUG_STUCK.is_set() {
                for c in t.cars.iter().filter(|c| c.stopped > 30.0) {
                    log::info!("  waiting {:.0} s: car {} ({}) lane {} at ({:.1}, {:.1}) lead {:?} why {:?} {:.1} junction {}", c.stopped, c.id, c.vehicle.ty.def.type_name, c.state.lane, c.vehicle.position.x, c.vehicle.position.y, c.lead_car, c.why.0, c.why.1, c.junction_why);
                }
            }
            for c in t.cars.iter().filter(|c| c.stopped > 60.0).take(4) {
                log::info!(
                    "  stuck {:.0} s at ({:.0}, {:.0}) on lane {} of {} ({}): {}",
                    c.stopped,
                    c.vehicle.position.x,
                    c.vehicle.position.y,
                    c.state.lane,
                    t.net.lanes.len(),
                    c.vehicle.ty.def.type_name,
                    c.holding.as_deref().unwrap_or("-")
                );
            }
        }
        log::info!("traffic: {} vehicles ({buses} of them buses), {} waiting at red lights, mean speed {:.1} km/h", t.cars.len(), t.held_at_red, t.cars.iter().map(|c| c.state.speed).sum::<f32>() / t.cars.len().max(1) as f32 * 3.6);
        for c in t.cars.iter().filter(|c| c.is_bus()) {
            log::info!("scheduled {} at ({:.1}, {:.1}, {:.1}) heading {:.0} speed {:.1} km/h, {} stops left, at_station={} dwell={:.1} delay={:+.0} s", c.vehicle.ty.def.type_name, c.vehicle.position.x, c.vehicle.position.y, c.vehicle.position.z, c.vehicle.heading, c.state.speed * 3.6, c.bus.as_ref().map(|b| b.stops.len()).unwrap_or(0), c.at_station(), c.standing_for(t.day_time), c.bus.as_ref().map(|b| b.delay).unwrap_or(0.0));
            if omsi_cfg::flags::DEBUG_PROPS.is_set() {
                for v in [
                    "Matrix_Nr",
                    "Matrix_TerminusL1",
                    "Matrix_TerminusL2",
                    "SetLineTo",
                ] {
                    log::info!("  ${v} = {:?}", c.vehicle.str_var(v));
                }
                for v in [
                    "AI_target_index",
                    "IBIS_TerminusIndex",
                    "Matrix_RefreshCursor",
                    "elec_busbar_main",
                    "Font_7x6",
                ] {
                    log::info!("  {v} = {:?}", c.vehicle.var(v));
                }
                log::info!(
                    "  hof: {:?}, fonts: {}",
                    c.vehicle.host.hof.as_ref().map(|h| h.name.clone()),
                    c.vehicle.host.fonts.entries.len()
                );
            }
            let st = &c.state;
            let lane = &t.net.lanes[st.lane];
            log::info!("  lane {} (key {:?} len {:.1}) s={:.1} route_index {} of {} planned_next {:?} next stop {:?} light {:?}", st.lane, lane.key, lane.length(), st.s, st.route_index, st.route.len(), st.planned_next, c.next_stop(), st.planned_next.and_then(|n| t.net.lanes[n].traffic_light));
        }
    }
}
