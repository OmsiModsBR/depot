# Contract: what omsi-app hands to the bake

Function (omsi-render `lighting::vehicle_sky` input port):

```text
bake(input: BlockingSetInput) -> Result<SkyVolume, BakeError>
```

`BlockingSetInput`:

- the type's meshes at rest in the vehicle frame (`omsi_geometry::MeshData`), one entry per mesh,
  with the transform of its rest pose;
- per mesh slot: alpha mode, transmap present, `no_z_write`, `no_z_check`, material diffuse
  colour and alpha, and the slot's texture mean colour/alpha (or none if the texture failed);
- the `[shadow]` flag per mesh and the renderer's `omsi_shadow_casters` option;
- the coupling points from the `.bus` file, if any;
- the vehicle's `[boundingbox]` (only for logging and the size limit, never for lighting).

`BakeError` is logged once per type with the model path; the vehicle is drawn without a record.

Store (input port): `register_type(key, volume)`, `release_type(key)`,
`set_pose(instance, key, pose)`, `record_of(instance) -> Option<u32>`, `upload(queue)` once per
frame.
