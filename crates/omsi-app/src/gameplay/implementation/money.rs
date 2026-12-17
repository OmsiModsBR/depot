//! Money on the cash desk: coins a passenger pays with (`[ticket_sale_money_point]`) and the
//! change the driver hands out with `GiveChangeCoin` (`[ticket_sale_change_point]`), and the
//! tickets torn off a ticket block, lying on the desk until the passenger takes them.
//! Everything on the desk can be clicked: the driver takes the passenger's money, puts change
//! back into the coin changer, or takes back a ticket torn off by mistake.

use crate::world::scene::World;
use glam::{DVec3, Mat4, Vec3};
use hashbrown::HashMap;
use omsi_content::Currency;
use omsi_geometry::{mesh_from_o3d, MeshData};
use omsi_render::{AlphaMode, MaterialId, MeshId, Renderer, Scene};
use omsi_sim::VehicleInstance;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A mesh loaded for the desk, with its triangles for the clicks.
pub type DeskMesh = (MeshId, Vec<MaterialId>, Arc<MeshData>);

/// What lies on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeskKind {
    /// A coin or note a passenger paid with (the driver takes it).
    Payment,
    /// A coin the driver handed out as change (it goes back into the changer).
    Change,
    /// A ticket torn off a block (the passenger takes it; the driver may take it back).
    Ticket,
}

/// One piece on the desk.
#[derive(Debug, Clone, PartialEq)]
pub struct DeskItem {
    pub instance: usize,
    /// Its place in the bus frame, or in its parent mesh's.
    pub local: Mat4,
    /// The coin's index in the currency, or the ticket's type.
    pub piece: usize,
    pub kind: DeskKind,
    /// The `[mesh_ident]` of the mesh it lies on.
    pub parent: Option<String>,
    /// Where it was drawn last, relative to the bus position (for the clicks).
    pub drawn: Mat4,
}

impl DeskItem {
    pub fn new(
        instance: usize,
        local: Mat4,
        piece: usize,
        kind: DeskKind,
        parent: Option<String>,
    ) -> DeskItem {
        DeskItem {
            instance,
            local,
            piece,
            kind,
            parent,
            drawn: local,
        }
    }
}

pub struct Money {
    pub currency: Option<Currency>,
    pub dir: PathBuf,
    pub meshes: HashMap<usize, DeskMesh>,
    /// The single tickets of the ticket pack by type (`Ticket_<n>_single.o3d`).
    pub ticket_meshes: HashMap<usize, Option<DeskMesh>>,
    pub placed: Vec<DeskItem>,
    /// Tickets torn off a block, put on the desk at the next sync.
    pub torn: Vec<usize>,
    pub hidden: Vec<usize>,
    pub rng: u64,
}

impl Money {
    pub fn new(root: &Path, money_system: &str) -> Money {
        let path = omsi_cfg::resolve_path(root, money_system);
        let currency = Currency::load(&path)
            .map_err(|e| log::warn!("money system {}: {e}", path.display()))
            .ok();
        if let Some(c) = &currency {
            log::info!(
                "money system {}: {} coins, {} bills",
                c.name,
                c.coins.len(),
                c.bills.len()
            );
        }
        Money::with_currency(
            currency,
            path.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
        )
    }

    /// An empty desk for this currency (its coins' files in `dir`).
    pub fn with_currency(currency: Option<Currency>, dir: PathBuf) -> Money {
        Money {
            currency,
            dir,
            meshes: HashMap::new(),
            ticket_meshes: HashMap::new(),
            placed: Vec::new(),
            torn: Vec::new(),
            hidden: Vec::new(),
            rng: 0x5151_7777,
        }
    }

    pub fn rand_f(&mut self) -> f32 {
        omsi_geometry::util::unit_f32(&mut self.rng)
    }

    /// Every coin and note of the currency as (index, value): the coins first, then the
    /// notes (index `coins.len() + k`). The passengers had only ever paid in coins - a
    /// Novi Sad fare of 65 dinars was always 20 + 20 + 20 + 5, never a 100 note.
    fn denominations(&self) -> Vec<(usize, f32)> {
        let Some(c) = &self.currency else {
            return Vec::new();
        };
        let n = c.coins.len();
        let mut all: Vec<(usize, f32)> = c
            .coins
            .iter()
            .enumerate()
            .map(|(i, (_, v))| (i, *v))
            .chain(c.bills.iter().enumerate().map(|(k, (_, v))| (n + k, *v)))
            .filter(|(_, v)| *v > 0.0)
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all
    }

    /// `value` in as few pieces as the currency allows, largest first; None when it cannot
    /// be paid exactly with them (a fraction smaller than the smallest coin).
    fn exact_pieces(all: &[(usize, f32)], value: f32) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        let mut left = value;
        for (i, v) in all {
            while left >= *v - 0.001 && out.len() < 40 {
                out.push(*i);
                left -= v;
            }
        }
        (left.abs() <= 0.001).then_some(out)
    }

    /// The fare exactly (no change due): coins and notes. (Capped at twelve coins and topped
    /// up with the smallest when that ran out, "exact" was not always exact.)
    pub fn exact_coins_for(&mut self, value: f32) -> Vec<usize> {
        let all = self.denominations();
        if let Some(out) = Self::exact_pieces(&all, value) {
            return out;
        }
        // not payable to the last cent: the nearest amount over it
        let mut out = Vec::new();
        let mut left = value;
        for (i, v) in &all {
            while left >= *v - 0.001 && out.len() < 40 {
                out.push(*i);
                left -= v;
            }
        }
        if left > 0.001 {
            if let Some((i, _)) = all.iter().rev().find(|(_, v)| *v >= left) {
                out.push(*i);
            }
        }
        out
    }

    /// What a passenger puts on the desk for `price`, as OMSI does it:
    /// coins drawn at random until they cover the price, then every coin that is not needed
    /// (the rest still covers the price less half the smallest coin) taken back again.
    pub fn omsi_coins_for(&mut self, price: f32) -> Vec<usize> {
        let values: Vec<f32> = match &self.currency {
            Some(c) => c.coins.iter().map(|(_, v)| *v).collect(),
            None => return Vec::new(),
        };
        if values.is_empty() || values.iter().all(|v| *v <= 0.0) {
            return self.exact_coins_for(price);
        }
        let half_smallest = self.smallest_value() / 2.0;
        let mut out: Vec<usize> = Vec::new();
        let mut sum = 0.0f32;
        while sum < price && out.len() < 200 {
            let k = ((self.rand_f() * values.len() as f32) as usize).min(values.len() - 1);
            sum += values[k];
            out.push(k);
        }
        let mut again = true;
        while again {
            again = false;
            for j in 0..out.len() {
                if price - half_smallest <= sum - values[out[j]] {
                    sum -= values[out[j]];
                    out.remove(j);
                    again = true;
                    break;
                }
            }
        }
        out
    }

    /// The value of the smallest coin (the tolerance of the change is half of it).
    pub fn smallest_value(&self) -> f32 {
        self.currency
            .as_ref()
            .and_then(|c| {
                c.coins
                    .iter()
                    .map(|(_, v)| *v)
                    .filter(|v| *v > 0.0)
                    .reduce(f32::min)
            })
            .unwrap_or(0.01)
    }

    /// How many coins lie on the change tray.
    pub fn change_count(&self) -> usize {
        self.placed
            .iter()
            .filter(|p| p.kind == DeskKind::Change)
            .count()
    }

    pub fn value_of(&self, coins: &[usize]) -> f32 {
        let Some(c) = &self.currency else { return 0.0 };
        let n = c.coins.len();
        coins
            .iter()
            .filter_map(|&i| {
                if i < n {
                    c.coins.get(i)
                } else {
                    c.bills.get(i - n)
                }
            })
            .map(|(_, v)| *v)
            .sum()
    }

    fn mesh(
        &mut self,
        world: &World,
        renderer: &Renderer,
        scene: &mut Scene,
        coin: usize,
    ) -> Option<DeskMesh> {
        if let Some(m) = self.meshes.get(&coin) {
            return Some(m.clone());
        }
        let c = self.currency.as_ref()?;
        let n = c.coins.len();
        let file = if coin < n {
            c.coins.get(coin)?.0.clone()
        } else {
            c.bills.get(coin - n)?.0.clone()
        };
        let m = load_desk_mesh(
            world,
            renderer,
            scene,
            &omsi_cfg::resolve_path(&self.dir, &file),
            AlphaMode::Opaque,
        )?;
        self.meshes.insert(coin, m.clone());
        Some(m)
    }

    /// The single ticket of type `n` of the pack in `pack_dir` (`Ticket_<n>_single.o3d`).
    fn ticket_mesh(
        &mut self,
        world: &World,
        renderer: &Renderer,
        scene: &mut Scene,
        pack_dir: &Path,
        n: usize,
    ) -> Option<DeskMesh> {
        if let Some(m) = self.ticket_meshes.get(&n) {
            return m.clone();
        }
        let file = pack_dir.join(format!("Ticket_{n}_single.o3d"));
        let m = omsi_cfg::vfs::is_file(&file)
            .then(|| load_desk_mesh(world, renderer, scene, &file, AlphaMode::Test))
            .flatten();
        if m.is_none() {
            log::warn!("ticket pack has no {}", file.display());
        }
        self.ticket_meshes.insert(n, m.clone());
        m
    }

    /// Put coins on a point of the cabin as OMSI does: each one flat at the
    /// point's height, somewhere in the variation rectangle and turned at random about the
    /// vertical. Nothing is stacked: the coins had been raised 3 mm per coin already lying
    /// there, so a driver clicking change built an endless tower on the tray.
    /// A point of `[ticket_sale_money_point_2]` / `[ticket_sale_change_point_2]` names the
    /// mesh (`parent`, its `[mesh_ident]`) the money lies on: it moves with that mesh - the
    /// change tray in a cash desk swinging with the driver's door (#1468).
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &mut self,
        world: &World,
        renderer: &Renderer,
        scene: &mut Scene,
        coins: &[usize],
        point: Vec3,
        var: [f32; 2],
        change: bool,
        parent: Option<&str>,
    ) {
        for coin in coins {
            let Some((id, mats, _)) = self.mesh(world, renderer, scene, *coin) else {
                continue;
            };
            let local = Self::coin_place(point, var, [self.rand_f(), self.rand_f(), self.rand_f()]);
            let inst = renderer.add_instance(scene, id, DVec3::ZERO, Mat4::IDENTITY, mats);
            let kind = if change {
                DeskKind::Change
            } else {
                DeskKind::Payment
            };
            self.placed.push(DeskItem::new(
                inst,
                local,
                *coin,
                kind,
                parent.map(str::to_string),
            ));
        }
    }

    /// Put the tickets torn off since the last call on the desk point, as the coins lie.
    #[allow(clippy::too_many_arguments)]
    pub fn place_torn_tickets(
        &mut self,
        world: &World,
        renderer: &Renderer,
        scene: &mut Scene,
        pack_dir: &Path,
        point: Vec3,
        var: [f32; 2],
        parent: Option<&str>,
    ) {
        for n in std::mem::take(&mut self.torn) {
            let Some((id, mats, _)) = self.ticket_mesh(world, renderer, scene, pack_dir, n) else {
                continue;
            };
            let local = Self::coin_place(point, var, [self.rand_f(), self.rand_f(), self.rand_f()]);
            let inst = renderer.add_instance(scene, id, DVec3::ZERO, Mat4::IDENTITY, mats);
            self.placed.push(DeskItem::new(
                inst,
                local,
                n,
                DeskKind::Ticket,
                parent.map(str::to_string),
            ));
        }
    }

    /// The type of the ticket lying on the desk last (torn off and not yet put down counts).
    pub fn lying_ticket(&self) -> Option<usize> {
        self.torn.last().copied().or_else(|| {
            self.placed
                .iter()
                .rev()
                .find(|p| p.kind == DeskKind::Ticket)
                .map(|p| p.piece)
        })
    }

    /// The piece on the desk a ray from `origin` along `dir` hits first, as (index in
    /// `placed`, distance along the ray).
    pub fn hit(&self, origin: DVec3, dir: Vec3, bus: &VehicleInstance) -> Option<(usize, f32)> {
        let o = (origin - bus.position).as_vec3();
        self.placed
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let data = match p.kind {
                    DeskKind::Ticket => self.ticket_meshes.get(&p.piece)?.as_ref()?.2.clone(),
                    _ => self.meshes.get(&p.piece)?.2.clone(),
                };
                omsi_geometry::ray_mesh(o, dir, &data, &p.drawn).map(|t| (i, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Take piece `i` off the desk (hidden at the next sync).
    pub fn take(&mut self, i: usize) -> Option<DeskItem> {
        (i < self.placed.len()).then(|| {
            let item = self.placed.remove(i);
            self.hidden.push(item.instance);
            item
        })
    }

    /// One coin's place on a point from three random numbers in 0..1: x and y (forward) in the
    /// variation, the height of the point itself, a turn of 2*pi*r about the vertical.
    pub fn coin_place(point: Vec3, var: [f32; 2], r: [f32; 3]) -> Mat4 {
        let local = point + Vec3::new((r[0] - 0.5) * var[0], (r[1] - 0.5) * var[1], 0.0);
        Mat4::from_translation(local) * Mat4::from_rotation_z(r[2] * std::f32::consts::TAU)
    }

    /// The passenger takes the ticket of type `piece` they asked for: that ticket leaves the
    /// desk (torn off and not yet put down counts); the money and any other ticket stay.
    pub fn take_ticket(&mut self, piece: usize) -> bool {
        if let Some(k) = self.torn.iter().rposition(|&n| n == piece) {
            self.torn.remove(k);
            return true;
        }
        let at = self
            .placed
            .iter()
            .rposition(|p| p.kind == DeskKind::Ticket && p.piece == piece);
        at.and_then(|i| self.take(i)).is_some()
    }

    /// Money paid or a ticket still lies on the desk: the next passenger waits until the
    /// driver took it (change on the tray does not hold them).
    pub fn holds_sale(&self) -> bool {
        !self.torn.is_empty() || self.placed.iter().any(|p| p.kind != DeskKind::Change)
    }

    /// OMSI's `change_take`: the driver sweeps the desk, the money paid, the change and the
    /// tickets alike. Returns which kinds were there, as (money paid, tickets).
    pub fn sweep(&mut self) -> (bool, bool) {
        let paid = self.placed.iter().any(|p| p.kind == DeskKind::Payment);
        let tickets =
            !self.torn.is_empty() || self.placed.iter().any(|p| p.kind == DeskKind::Ticket);
        self.clear_all();
        (paid, tickets)
    }

    /// Remove the payment and the tickets (the passenger took the ticket, the driver the
    /// money) or the change (the passenger takes it).
    pub fn clear(&mut self, change: bool) {
        let (gone, keep): (Vec<_>, Vec<_>) = self
            .placed
            .drain(..)
            .partition(|p| (p.kind == DeskKind::Change) == change);
        self.hidden.extend(gone.into_iter().map(|p| p.instance));
        self.placed = keep;
        if !change {
            self.torn.clear();
        }
    }

    /// Remove everything on the desk, payment and change: the driver left this bus, and the
    /// coins stay with it instead of following the player into the next one.
    pub fn clear_all(&mut self) {
        self.hidden
            .extend(self.placed.drain(..).map(|p| p.instance));
        self.torn.clear();
    }

    /// Hide the removed coins now (`sync` does it too, but only while a bus is driven).
    pub fn hide_removed(&mut self, renderer: &Renderer, scene: &mut Scene) {
        for inst in self.hidden.drain(..) {
            renderer.set_params(scene, inst, &[], false, &[]);
        }
    }

    pub fn change_value(&self) -> f32 {
        let coins: Vec<usize> = self
            .placed
            .iter()
            .filter(|p| p.kind == DeskKind::Change)
            .map(|p| p.piece)
            .collect();
        self.value_of(&coins)
    }

    pub fn sync(&mut self, renderer: &Renderer, scene: &mut Scene, bus: &VehicleInstance) {
        self.hide_removed(renderer, scene);
        let rot = bus.body_rotation();
        let mesh_of = |name: &str| -> Mat4 {
            let defs = &bus.ty.model.meshes;
            bus.ty
                .meshes
                .iter()
                .rposition(|m| {
                    defs.get(m.def_index)
                        .and_then(|d| d.mesh_ident.as_deref())
                        .is_some_and(|n| n.trim().eq_ignore_ascii_case(name.trim()))
                })
                .and_then(|i| bus.mesh_transforms.get(i).copied())
                .unwrap_or(Mat4::IDENTITY)
        };
        for p in &mut self.placed {
            let on = p.parent.as_deref().map(mesh_of).unwrap_or(Mat4::IDENTITY);
            p.drawn = rot * on * p.local;
            renderer.set_transform(scene, p.instance, bus.position, p.drawn);
        }
    }
}

/// A mesh of the desk (a coin, a note, a ticket, a ticket block) with its textures from its
/// own folder or the global `Texture` folder.
fn load_desk_mesh(
    world: &World,
    renderer: &Renderer,
    scene: &mut Scene,
    file: &Path,
    alpha: AlphaMode,
) -> Option<DeskMesh> {
    let m = omsi_o3d::load_mesh(file)
        .map_err(|e| log::warn!("{e}"))
        .ok()?;
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let dirs = [dir, omsi_cfg::resolve_path(&world.root, "Texture")];
    let dirs_ref: Vec<&Path> = dirs.iter().map(|p| p.as_path()).collect();
    let mats: Vec<MaterialId> = m
        .materials
        .iter()
        .map(|mat| {
            let tex = omsi_texture::find_texture(&mat.texture, &dirs_ref)
                .and_then(|p| world.textures.get_gpu_fast(&p))
                .map(|(img, _)| renderer.add_texture_data(scene, &img));
            renderer.add_material(scene, tex, alpha, [1.0; 4], false)
        })
        .collect();
    let data = mesh_from_o3d(&m);
    let id = renderer.add_mesh(scene, &data);
    Some((id, mats, Arc::new(data)))
}

/// The tear-off ticket blocks of a bus without a ticket printer: the ticket pack's
/// `Ticket_<n>_block.o3d` hung on the bus's `[new_attachment]` point n (the stock SD's
/// "ticket block attach points"), moving with the bus. A click on block n tears off a
/// ticket of type n - `GivenTicket` n, as a printer's script hands one over (#1413).
pub struct TicketBlocks {
    /// The bus type and the pack they were made for.
    pub made_for: (PathBuf, PathBuf),
    /// (instance, place in the bus frame, ticket type, the mesh for clicks)
    blocks: Vec<(usize, Mat4, usize, Arc<MeshData>)>,
}

impl TicketBlocks {
    pub fn new(
        world: &World,
        renderer: &Renderer,
        scene: &mut Scene,
        bus: &VehicleInstance,
        pack: &Path,
    ) -> TicketBlocks {
        let dir = pack.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut blocks = Vec::new();
        for (n, a) in bus.ty.def.attachments.iter().enumerate() {
            let file = dir.join(format!("Ticket_{n}_block.o3d"));
            if !omsi_cfg::vfs::is_file(&file) {
                continue;
            }
            let Some((id, mats, data)) =
                load_desk_mesh(world, renderer, scene, &file, AlphaMode::Test)
            else {
                continue;
            };
            let inst = renderer.add_instance(scene, id, DVec3::ZERO, Mat4::IDENTITY, mats);
            let local = crate::world::tiles::attachment_matrix(&omsi_scenery::sco::Attachment {
                ops: a.ops.clone(),
            });
            blocks.push((inst, local, n, data));
        }
        if !blocks.is_empty() {
            log::info!(
                "ticket blocks: {} of {} on the bus",
                blocks.len(),
                dir.display()
            );
        }
        TicketBlocks {
            made_for: (bus.ty.def.path.clone(), pack.to_path_buf()),
            blocks,
        }
    }

    /// Take the blocks out of the scene for good: their bus was removed or left for another.
    pub fn remove(self, renderer: &Renderer, scene: &mut Scene) {
        for (inst, ..) in self.blocks {
            renderer.remove_instance(scene, inst);
        }
    }

    pub fn sync(&self, renderer: &Renderer, scene: &mut Scene, bus: &VehicleInstance) {
        let rot = bus.body_rotation();
        for (inst, local, _, _) in &self.blocks {
            renderer.set_transform(scene, *inst, bus.position, rot * *local);
        }
    }

    /// The ticket type of the block a ray from `origin` along `dir` hits first, and the
    /// distance along the ray.
    pub fn hit(&self, origin: DVec3, dir: Vec3, bus: &VehicleInstance) -> Option<(usize, f32)> {
        let o = (origin - bus.position).as_vec3();
        let rot = bus.body_rotation();
        self.blocks
            .iter()
            .filter_map(|(_, local, n, data)| {
                omsi_geometry::ray_mesh(o, dir, data, &(rot * *local)).map(|t| (*n, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}
