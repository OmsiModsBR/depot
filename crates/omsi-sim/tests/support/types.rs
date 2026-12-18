//! Vehicle types for the tests: a `.bus` definition without model files, whose scripts only
//! declare the variables a test writes as a script would (no script runs).

use omsi_model::Model;
use omsi_script::Program;
use omsi_sim::vehicle::VehicleMesh;
use omsi_sim::VehicleType;
use omsi_vehicle::Vehicle;
use std::path::PathBuf;
use std::sync::Arc;

/// The type of `def` with `model` (no files behind it) and `program`, and nothing else: no
/// meshes, paint schemes or boxes. Fill in what a test needs with `..bare(...)`.
pub fn bare(def: Vehicle, model: Model, program: Program) -> VehicleType {
    VehicleType {
        def: def.into(),
        model,
        model_dir: PathBuf::new(),
        program: program.into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    }
}

/// A script set that only declares the variables `names`.
pub fn declaring<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Program {
    let mut program = Program::default();
    for n in names {
        program.declare_var(n.as_ref());
    }
    program
}

/// The type of `def` with no model, its scripts declaring only the variables `names`.
pub fn scripted<S: AsRef<str>>(
    def: Vehicle,
    names: impl IntoIterator<Item = S>,
) -> Arc<VehicleType> {
    Arc::new(bare(def, Model::default(), declaring(names)))
}

/// A mesh of the type standing for the model's mesh `def_index`, with nothing in it.
pub fn empty_mesh(def_index: usize) -> VehicleMesh {
    VehicleMesh {
        def_index,
        data: Default::default(),
        file: PathBuf::new(),
        materials: Vec::new(),
        overrides: Vec::new(),
        pivot: glam::Mat4::IDENTITY,
        viewpoint: 0,
        skin: Vec::new(),
        keep_winding: false,
        tree: Default::default(),
    }
}
